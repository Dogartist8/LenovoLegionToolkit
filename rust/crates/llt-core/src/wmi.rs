//! Minimal WMI client (C#: `System/Management/WMI*.cs`).

use std::{cell::RefCell, collections::HashMap};

use windows::{
    core::{BSTR, PCWSTR},
    Win32::{
        Foundation::RPC_E_CHANGED_MODE,
        System::{
            Com::{
                CoCreateInstance, CoInitializeEx, CoSetProxyBlanket, CLSCTX_INPROC_SERVER,
                COINIT_MULTITHREADED, EOAC_NONE, RPC_C_AUTHN_LEVEL_CALL,
                RPC_C_IMP_LEVEL_IMPERSONATE,
            },
            Ole::{SafeArrayGetElement, SafeArrayGetLBound, SafeArrayGetUBound},
            Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE},
            Variant::{
                VARIANT, VT_ARRAY, VT_BOOL, VT_BSTR, VT_I2, VT_I4, VT_TYPEMASK, VT_UI1, VT_UI2,
                VT_UI4,
            },
            Wmi::{
                IWbemClassObject, IWbemLocator, IWbemServices, WbemLocator, WBEM_FLAG_FORWARD_ONLY,
                WBEM_FLAG_RETURN_IMMEDIATELY, WBEM_FLAG_RETURN_WBEM_COMPLETE, WBEM_INFINITE,
            },
        },
    },
};

use crate::{Error, Result};

pub const ROOT_WMI: &str = "ROOT\\WMI";
pub const CIMV2: &str = "ROOT\\CIMV2";

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Int(i32),
    Str(String),
    Array(Vec<i32>),
}

/// One WMI object: a query row or the output of a method.
pub struct Object(IWbemClassObject);

impl Object {
    pub fn get(&self, name: &str) -> Result<Value> {
        let name = wide(name);
        let mut var = VARIANT::default();
        unsafe { self.0.Get(PCWSTR(name.as_ptr()), 0, &mut var, None, None)? };
        from_variant(&var)
    }

    pub fn int(&self, name: &str) -> Result<i32> {
        match self.get(name)? {
            Value::Int(v) => Ok(v),
            other => Err(Error::Other(format!("WMI property {name} is {other:?}"))),
        }
    }

    pub fn string(&self, name: &str) -> Result<String> {
        match self.get(name)? {
            Value::Str(v) => Ok(v),
            Value::Null => Ok(String::new()),
            other => Err(Error::Other(format!("WMI property {name} is {other:?}"))),
        }
    }

    /// Integer array; null counts as empty.
    pub fn array(&self, name: &str) -> Result<Vec<i32>> {
        match self.get(name)? {
            Value::Array(v) => Ok(v),
            Value::Null => Ok(Vec::new()),
            other => Err(Error::Other(format!("WMI property {name} is {other:?}"))),
        }
    }
}

pub fn query(namespace: &str, wql: &str) -> Result<Vec<Object>> {
    let services = services(namespace)?;
    let mut rows = Vec::new();
    unsafe {
        let iter = services.ExecQuery(
            &BSTR::from("WQL"),
            &BSTR::from(wql),
            WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
            None,
        )?;
        loop {
            let mut row = [None];
            let mut returned = 0;
            iter.Next(WBEM_INFINITE, &mut row, &mut returned).ok()?;
            match row[0].take() {
                Some(obj) if returned > 0 => rows.push(Object(obj)),
                _ => return Ok(rows),
            }
        }
    }
}

/// Calls `method` on the first instance of `class` in `ROOT\WMI`.
pub fn call(class: &str, method: &str, params: &[(&str, i32)]) -> Result<Object> {
    let instance = query(ROOT_WMI, &format!("SELECT * FROM {class}"))?
        .into_iter()
        .next()
        .ok_or_else(|| Error::Unsupported(class.into()))?;
    let path = instance.string("__PATH")?;
    let services = services(ROOT_WMI)?;
    let method_w = wide(method);
    unsafe {
        let mut class_obj = None;
        services.GetObject(
            &BSTR::from(class),
            WBEM_FLAG_RETURN_WBEM_COMPLETE,
            None,
            Some(&mut class_obj),
            None,
        )?;
        let class_obj = class_obj.ok_or_else(|| Error::Unsupported(class.into()))?;

        let (mut in_sig, mut out_sig) = (None, None);
        class_obj.GetMethod(PCWSTR(method_w.as_ptr()), 0, &mut in_sig, &mut out_sig)?;

        let input = in_sig.map(|sig| sig.SpawnInstance(0)).transpose()?;
        for (name, value) in params {
            let input = input
                .as_ref()
                .ok_or_else(|| Error::Other(format!("{class}.{method} takes no parameters")))?;
            let name = wide(name);
            input.Put(PCWSTR(name.as_ptr()), 0, &VARIANT::from(*value), 0)?;
        }

        let mut out = None;
        services.ExecMethod(
            &BSTR::from(path),
            &BSTR::from(method),
            WBEM_FLAG_RETURN_WBEM_COMPLETE,
            None,
            input.as_ref(),
            Some(&mut out),
            None,
        )?;
        // Methods without outputs may return no object; hand back the instance so callers that
        // ignore the result work, and those that need a property get a clear error.
        Ok(out.map_or(instance, Object))
    }
}

fn services(namespace: &str) -> Result<IWbemServices> {
    thread_local! {
        static CONNECTIONS: RefCell<HashMap<String, IWbemServices>> = RefCell::default();
    }
    if let Some(s) = CONNECTIONS.with_borrow(|c| c.get(namespace).cloned()) {
        return Ok(s);
    }
    let connected = unsafe {
        let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
        if hr != RPC_E_CHANGED_MODE {
            hr.ok()?;
        }
        let locator: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
        let empty = BSTR::new();
        let s = locator.ConnectServer(
            &BSTR::from(namespace),
            &empty,
            &empty,
            &empty,
            0,
            &empty,
            None,
        )?;
        CoSetProxyBlanket(
            &s,
            RPC_C_AUTHN_WINNT,
            RPC_C_AUTHZ_NONE,
            None,
            RPC_C_AUTHN_LEVEL_CALL,
            RPC_C_IMP_LEVEL_IMPERSONATE,
            None,
            EOAC_NONE,
        )?;
        s
    };
    CONNECTIONS.with_borrow_mut(|c| c.insert(namespace.into(), connected.clone()));
    Ok(connected)
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn from_variant(var: &VARIANT) -> Result<Value> {
    let vt = var.vt();
    // SAFETY: each union field is only read when `vt` says it is the active one.
    unsafe {
        let data = &var.Anonymous.Anonymous.Anonymous;
        if vt.0 & VT_ARRAY.0 != 0 {
            let psa = data.parray;
            let (low, high) = (SafeArrayGetLBound(psa, 1)?, SafeArrayGetUBound(psa, 1)?);
            let item = vt.0 & VT_TYPEMASK.0;
            let mut values = Vec::new();
            for i in low..=high {
                let mut raw = 0u32;
                if ![VT_I4.0, VT_UI4.0, VT_I2.0, VT_UI2.0, VT_UI1.0].contains(&item) {
                    return Err(Error::Other(format!("unhandled WMI array type {item}")));
                }
                SafeArrayGetElement(psa, &i, (&raw mut raw).cast())?;
                values.push(raw as i32);
            }
            return Ok(Value::Array(values));
        }
        Ok(match vt {
            VT_I4 => Value::Int(data.lVal),
            VT_UI4 => Value::Int(data.ulVal as i32),
            VT_I2 => Value::Int(data.iVal.into()),
            VT_UI2 => Value::Int(data.uiVal.into()),
            VT_UI1 => Value::Int(data.bVal.into()),
            VT_BOOL => Value::Int(data.boolVal.as_bool().into()),
            VT_BSTR => Value::Str(data.bstrVal.to_string()),
            t if t.0 <= 1 => Value::Null, // VT_EMPTY, VT_NULL
            t => return Err(Error::Other(format!("unhandled WMI type {}", t.0))),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_public_class() {
        let rows = query(CIMV2, "SELECT * FROM Win32_OperatingSystem").unwrap();
        assert!(!rows[0].string("BuildNumber").unwrap().is_empty());
    }

    #[test]
    fn invalid_query_is_an_error() {
        assert!(query(CIMV2, "SELECT * FROM No_Such_Class_LLT").is_err());
    }
}
