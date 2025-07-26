use sqlparser::ast::{Expr, Query, SelectItem, TableWithJoins};

#[derive(Debug, Clone)]
pub struct SelectQuery {
    pub tbl_name: String,
    pub columns: Vec<SelectItem>,   // Only non-function columns
    pub functions: Vec<SelectItem>, // Only function expressions
    pub joins: Vec<TableWithJoins>,
    pub where_clause: Option<Expr>,
}

impl SelectQuery {
    pub fn new(query: Query) -> Self {
        let select_body = query.body.as_select().expect("Expected SELECT");
        let tbl_name = select_body.from[0].relation.to_string();

        let mut columns = Vec::new();
        let mut functions = Vec::new();
        for item in &select_body.projection {
            match item {
                SelectItem::UnnamedExpr(Expr::Function(_))
                | SelectItem::ExprWithAlias {
                    expr: Expr::Function(_),
                    ..
                } => {
                    functions.push(item.clone());
                }
                _ => {
                    columns.push(item.clone());
                }
            }
        }

        let joins = select_body.from.clone();
        let where_clause = select_body.selection.clone();

        SelectQuery {
            tbl_name,
            columns,
            functions,
            joins,
            where_clause,
        }
    }

    pub fn aggragate(&self) {}
    pub fn print(&self) {}
}
