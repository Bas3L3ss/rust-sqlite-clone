use anyhow::{bail, Result};
use sqlparser::ast::{Expr, FunctionArguments, SelectItem};

use crate::{
    query_structs::select_query::SelectQuery, utils::get_supported_function::get_supported_func,
};

pub struct SelectColumnHelper;

impl SelectColumnHelper {
    pub fn extract_select_columns(query: &SelectQuery) -> Result<(bool, Vec<String>, bool)> {
        let mut has_wildcard = false;
        let mut selected_col_names = Vec::new();
        let mut wants_rowid = false;

        for item in &query.columns {
            match item {
                SelectItem::Wildcard(_) => {
                    if query.columns.len() != 1 {
                        bail!("Wildcard '*' must be the only column in the select list.");
                    }
                    has_wildcard = true;
                    break;
                }
                SelectItem::UnnamedExpr(Expr::Wildcard(_)) => {
                    has_wildcard = true;
                    break;
                }
                SelectItem::UnnamedExpr(Expr::Identifier(ident)) => {
                    if ident.value.eq_ignore_ascii_case("rowid") {
                        wants_rowid = true;
                    } else {
                        selected_col_names.push(ident.value.clone());
                    }
                }
                SelectItem::UnnamedExpr(expr) => {
                    if let Expr::Identifier(ident) = expr {
                        if ident.value.eq_ignore_ascii_case("rowid") {
                            wants_rowid = true;
                        } else {
                            selected_col_names.push(ident.value.clone());
                        }
                    } else if let Expr::Function(f) = expr {
                        let func_name = f.name.to_string().to_lowercase();
                        if get_supported_func(&func_name) {
                            if let FunctionArguments::List(args) = &f.args {
                                for arg in &args.args {
                                    let arg_str = arg.to_string();
                                    if arg_str == "*" {
                                        has_wildcard = true;
                                    } else if arg_str.eq_ignore_ascii_case("rowid") {
                                        wants_rowid = true;
                                    } else {
                                        selected_col_names.push(arg_str);
                                    }
                                }
                            }
                        } else {
                            bail!("Unsupported function: {}", func_name);
                        }
                    } else {
                        let expr_str = expr.to_string();
                        if expr_str.eq_ignore_ascii_case("rowid") {
                            wants_rowid = true;
                        } else {
                            selected_col_names.push(expr_str);
                        }
                    }
                }
                SelectItem::ExprWithAlias { expr, alias } => {
                    if let Expr::Identifier(ident) = expr {
                        if ident.value.eq_ignore_ascii_case("rowid") {
                            wants_rowid = true;
                        } else {
                            selected_col_names.push(alias.value.clone());
                        }
                    }
                }
                other => {
                    bail!("Unsupported select type {other}")
                }
            }
        }

        if let Some(expr) = &query.where_clause {
            Self::extract_columns_from_expr(expr, &mut selected_col_names, &mut wants_rowid)?;
        }

        Ok((has_wildcard, selected_col_names, wants_rowid))
    }

    pub fn extract_columns_from_expr(
        expr: &Expr,
        col_names: &mut Vec<String>,
        wants_rowid: &mut bool,
    ) -> Result<()> {
        use sqlparser::ast::Expr::*;
        match expr {
            Identifier(ident) => {
                if ident.value.eq_ignore_ascii_case("rowid") {
                    *wants_rowid = true;
                } else if !col_names.contains(&ident.value) {
                    col_names.push(ident.value.clone());
                }
                Ok(())
            }
            CompoundIdentifier(idents) => {
                if let Some(last) = idents.last() {
                    if last.value.eq_ignore_ascii_case("rowid") {
                        *wants_rowid = true;
                    } else if !col_names.contains(&last.value) {
                        col_names.push(last.value.clone());
                    }
                }
                Ok(())
            }
            BinaryOp { left, right, .. } => {
                Self::extract_columns_from_expr(left, col_names, wants_rowid)?;
                Self::extract_columns_from_expr(right, col_names, wants_rowid)?;
                Ok(())
            }
            Like { expr, pattern, .. } => {
                Self::extract_columns_from_expr(expr, col_names, wants_rowid)?;
                Self::extract_columns_from_expr(pattern, col_names, wants_rowid)?;
                Ok(())
            }
            IsNull(expr) | IsNotNull(expr) => {
                Self::extract_columns_from_expr(expr, col_names, wants_rowid)?;
                Ok(())
            }
            Between {
                expr, low, high, ..
            } => {
                Self::extract_columns_from_expr(expr, col_names, wants_rowid)?;
                Self::extract_columns_from_expr(low, col_names, wants_rowid)?;
                Self::extract_columns_from_expr(high, col_names, wants_rowid)?;
                Ok(())
            }
            InList { expr, list, .. } => {
                Self::extract_columns_from_expr(expr, col_names, wants_rowid)?;
                for item in list {
                    Self::extract_columns_from_expr(item, col_names, wants_rowid)?;
                }
                Ok(())
            }
            Nested(e) => {
                Self::extract_columns_from_expr(e, col_names, wants_rowid)?;
                Ok(())
            }
            Value(_val) => Ok(()),
            other => {
                bail!("Unsupported expression {other:#?}")
            }
        }
    }
}
