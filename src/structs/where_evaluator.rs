use std::{any::Any, collections::HashMap};

use anyhow::{anyhow, bail, Result};
use sqlparser::ast::{DataType, Expr};

use crate::utils::{clone_box_any::clone_box_any, get_dynamic_value::get_dynamic_value};

pub struct WhereEvaluator;

impl WhereEvaluator {
    pub fn validate_where(
        expr: &Expr,
        body: &[(DataType, Box<dyn Any>)],
        cols: &HashMap<String, usize>,
    ) -> Result<bool> {
        use sqlparser::ast::Expr::*;

        fn get_col_value<'a>(
            col_name: &str,
            body: &'a [(DataType, Box<dyn Any>)],
            cols: &HashMap<String, usize>,
        ) -> Option<&'a (DataType, Box<dyn Any>)> {
            cols.get(col_name).and_then(|&idx| body.get(idx))
        }

        fn eval(
            expr: &Expr,
            body: &[(DataType, Box<dyn Any>)],
            cols: &HashMap<String, usize>,
        ) -> Result<Box<dyn Any>> {
            match expr {
                Identifier(ident) => {
                    let col = get_col_value(&ident.value, body, cols)
                        .ok_or_else(|| anyhow!("Column '{}' not found", ident.value))?;
                    Ok(clone_box_any(&col.1))
                }
                Value(s) => match &s.value {
                    sqlparser::ast::Value::Number(s, _) => Ok(Box::new(s.clone().parse::<u64>()?)),
                    sqlparser::ast::Value::SingleQuotedString(ref s)
                    | sqlparser::ast::Value::DoubleQuotedString(ref s) => {
                        Ok(Box::new(s.clone().to_string()))
                    }
                    sqlparser::ast::Value::Boolean(b) => Ok(Box::new(*b)),
                    sqlparser::ast::Value::NationalStringLiteral(ref s) => {
                        Ok(Box::new(s.clone().to_string()))
                    }
                    sqlparser::ast::Value::EscapedStringLiteral(ref s) => {
                        Ok(Box::new(s.clone().to_string()))
                    }
                    _ => bail!("Unsupported value literal in WHERE: {:?}", s.value),
                },
                BinaryOp { left, op, right } => {
                    let l = eval(left, body, cols)?;
                    let r = eval(right, body, cols)?;

                    use sqlparser::ast::BinaryOperator::*;
                    let res = match op {
                        Eq => {
                            if let (Some(l), Some(r)) =
                                (l.downcast_ref::<u64>(), r.downcast_ref::<u64>())
                            {
                                *l == *r
                            } else if let (Some(l), Some(r)) =
                                (l.downcast_ref::<String>(), r.downcast_ref::<String>())
                            {
                                *l == *r
                            } else if let (Some(l), Some(r)) =
                                (l.downcast_ref::<u64>(), r.downcast_ref::<String>())
                            {
                                if let Ok(r_num) = r.parse::<u64>() {
                                    *l == r_num
                                } else {
                                    false
                                }
                            } else if let (Some(l), Some(r)) =
                                (l.downcast_ref::<String>(), r.downcast_ref::<u64>())
                            {
                                if let Ok(l_num) = l.parse::<u64>() {
                                    l_num == *r
                                } else {
                                    false
                                }
                            } else {
                                false
                            }
                        }
                        NotEq => {
                            if let (Some(l), Some(r)) =
                                (l.downcast_ref::<u64>(), r.downcast_ref::<u64>())
                            {
                                *l != *r
                            } else if let (Some(l), Some(r)) =
                                (l.downcast_ref::<String>(), r.downcast_ref::<String>())
                            {
                                *l != *r
                            } else if let (Some(l), Some(r)) =
                                (l.downcast_ref::<u64>(), r.downcast_ref::<String>())
                            {
                                if let Ok(r_num) = r.parse::<u64>() {
                                    *l != r_num
                                } else {
                                    true
                                }
                            } else if let (Some(l), Some(r)) =
                                (l.downcast_ref::<String>(), r.downcast_ref::<u64>())
                            {
                                if let Ok(l_num) = l.parse::<u64>() {
                                    l_num != *r
                                } else {
                                    true
                                }
                            } else {
                                true
                            }
                        }
                        Gt => {
                            if let (Some(l), Some(r)) =
                                (l.downcast_ref::<u64>(), r.downcast_ref::<u64>())
                            {
                                *l > *r
                            } else if let (Some(l), Some(r)) =
                                (l.downcast_ref::<String>(), r.downcast_ref::<String>())
                            {
                                *l > *r
                            } else if let (Some(l), Some(r)) =
                                (l.downcast_ref::<u64>(), r.downcast_ref::<String>())
                            {
                                if let Ok(r_num) = r.parse::<u64>() {
                                    *l > r_num
                                } else {
                                    false
                                }
                            } else if let (Some(l), Some(r)) =
                                (l.downcast_ref::<String>(), r.downcast_ref::<u64>())
                            {
                                if let Ok(l_num) = l.parse::<u64>() {
                                    l_num > *r
                                } else {
                                    false
                                }
                            } else {
                                false
                            }
                        }
                        Lt => {
                            if let (Some(l), Some(r)) =
                                (l.downcast_ref::<u64>(), r.downcast_ref::<u64>())
                            {
                                *l < *r
                            } else if let (Some(l), Some(r)) =
                                (l.downcast_ref::<String>(), r.downcast_ref::<String>())
                            {
                                *l < *r
                            } else if let (Some(l), Some(r)) =
                                (l.downcast_ref::<u64>(), r.downcast_ref::<String>())
                            {
                                if let Ok(r_num) = r.parse::<u64>() {
                                    *l < r_num
                                } else {
                                    false
                                }
                            } else if let (Some(l), Some(r)) =
                                (l.downcast_ref::<String>(), r.downcast_ref::<u64>())
                            {
                                if let Ok(l_num) = l.parse::<u64>() {
                                    l_num < *r
                                } else {
                                    false
                                }
                            } else {
                                false
                            }
                        }
                        GtEq => {
                            if let (Some(l), Some(r)) =
                                (l.downcast_ref::<u64>(), r.downcast_ref::<u64>())
                            {
                                *l >= *r
                            } else if let (Some(l), Some(r)) =
                                (l.downcast_ref::<String>(), r.downcast_ref::<String>())
                            {
                                *l >= *r
                            } else if let (Some(l), Some(r)) =
                                (l.downcast_ref::<u64>(), r.downcast_ref::<String>())
                            {
                                if let Ok(r_num) = r.parse::<u64>() {
                                    *l >= r_num
                                } else {
                                    false
                                }
                            } else if let (Some(l), Some(r)) =
                                (l.downcast_ref::<String>(), r.downcast_ref::<u64>())
                            {
                                if let Ok(l_num) = l.parse::<u64>() {
                                    l_num >= *r
                                } else {
                                    false
                                }
                            } else {
                                false
                            }
                        }
                        LtEq => {
                            if let (Some(l), Some(r)) =
                                (l.downcast_ref::<u64>(), r.downcast_ref::<u64>())
                            {
                                *l <= *r
                            } else if let (Some(l), Some(r)) =
                                (l.downcast_ref::<String>(), r.downcast_ref::<String>())
                            {
                                *l <= *r
                            } else if let (Some(l), Some(r)) =
                                (l.downcast_ref::<u64>(), r.downcast_ref::<String>())
                            {
                                if let Ok(r_num) = r.parse::<u64>() {
                                    *l <= r_num
                                } else {
                                    false
                                }
                            } else if let (Some(l), Some(r)) =
                                (l.downcast_ref::<String>(), r.downcast_ref::<u64>())
                            {
                                if let Ok(l_num) = l.parse::<u64>() {
                                    l_num <= *r
                                } else {
                                    false
                                }
                            } else {
                                false
                            }
                        }
                        And => {
                            let l: bool = get_dynamic_value(&l);
                            let r: bool = get_dynamic_value(&r);
                            l && r
                        }
                        Or => {
                            let l: bool = get_dynamic_value(&l);
                            let r: bool = get_dynamic_value(&r);
                            l || r
                        }
                        _ => bail!("Unsupported binary operator: {op:?}"),
                    };
                    Ok(Box::new(res))
                }
                IsNull(expr) => {
                    let v = eval(expr, body, cols)?;
                    let is_null = v.downcast_ref::<()>().is_some();
                    Ok(Box::new(is_null))
                }
                IsNotNull(expr) => {
                    let v = eval(expr, body, cols)?;
                    let is_not_null = !v.downcast_ref::<()>().is_some();
                    Ok(Box::new(is_not_null))
                }
                Nested(e) => eval(e, body, cols),
                _ => bail!("Unsupported WHERE clause expression: {expr:?}"),
            }
        }

        let result = eval(expr, body, cols)?;
        if let Some(b) = result.downcast_ref::<bool>() {
            Ok(*b)
        } else if let Some(u) = result.downcast_ref::<u64>() {
            Ok(*u != 0)
        } else {
            Ok(false)
        }
    }
}
