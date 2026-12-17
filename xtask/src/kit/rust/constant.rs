//! Values a Rust source file declares, read without compiling it.

use syn::{Expr, Item, Lit, Type};

/// The strings of `const <name>: [&str; N] = [...]` in `source`, or why there are none.
pub fn string_array(source: &str, name: &str) -> Result<Vec<String>, String> {
    let file =
        syn::parse_file(source).map_err(|error| format!("cannot parse the source: {error}"))?;
    let constant = file
        .items
        .iter()
        .find_map(|item| match item {
            Item::Const(constant) if constant.ident == name => Some(constant),
            _ => None,
        })
        .ok_or_else(|| format!("no {name} constant"))?;
    let declared = match constant.ty.as_ref() {
        Type::Array(array) => match &array.len {
            Expr::Lit(syn::ExprLit {
                lit: Lit::Int(length),
                ..
            }) => length.base10_parse::<usize>().ok(),
            _ => None,
        },
        _ => None,
    }
    .ok_or_else(|| format!("{name} is not declared as an array of a literal length"))?;
    let Expr::Array(array) = constant.expr.as_ref() else {
        return Err(format!("{name} is not an array literal"));
    };
    let rows = array
        .elems
        .iter()
        .map(|element| match element {
            Expr::Lit(syn::ExprLit {
                lit: Lit::Str(text),
                ..
            }) => Ok(text.value()),
            _ => Err(format!("{name} holds more than plain string literals")),
        })
        .collect::<Result<Vec<_>, _>>()?;
    if rows.is_empty() || rows.len() != declared {
        return Err(format!(
            "{name} declares {declared} rows but holds {}",
            rows.len()
        ));
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_strings_come_back_in_order() {
        assert_eq!(
            string_array(
                "use x::y;\nconst ROWS: [&str; 2] = [\"a\", \"b\"];\n",
                "ROWS"
            ),
            Ok(vec!["a".to_owned(), "b".to_owned()])
        );
    }

    #[test]
    fn a_missing_short_or_computed_array_is_refused() {
        assert_eq!(
            string_array("const OTHER: [&str; 1] = [\"a\"];", "ROWS"),
            Err("no ROWS constant".to_owned())
        );
        assert_eq!(
            string_array("const ROWS: [&str; 3] = [\"a\", \"b\"];", "ROWS"),
            Err("ROWS declares 3 rows but holds 2".to_owned())
        );
        assert_eq!(
            string_array("const ROWS: [&str; 1] = [concat!(\"a\")];", "ROWS"),
            Err("ROWS holds more than plain string literals".to_owned())
        );
    }
}
