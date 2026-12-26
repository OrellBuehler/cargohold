use cargohold_js::{Js, Prop};

pub fn payment_total(base_price: impl Js, price_conditions: impl Js, field_values: impl Js) -> f64 {
    let field_values = field_values.to_object();
    let mut total = if base_price.is_undefined() {
        0.0
    } else {
        base_price.to_number()
    };
    for rule in price_conditions.list().into_iter().flatten() {
        let field = rule.prop("fieldToUse").to_text();
        let value = field_values.prop(&field);
        let condition = rule.prop("condition").to_text();
        let expected = rule.prop("valueForCondition");
        let applies = value.is_truthy()
            && match condition.as_str() {
                "hasValue" => true,
                "equals" => value.is(expected),
                "notEquals" => !value.is(expected),
                _ => false,
            };
        if !applies {
            continue;
        }
        let amount = match rule.prop("valueType").is("valueOfField") {
            true => value,
            false => rule.prop("valueForOperator"),
        }
        .to_number();
        match rule.prop("operator").to_text().as_str() {
            "add" => total += amount,
            "divide" => total /= amount,
            "multiply" => total *= amount,
            "subtract" => total -= amount,
            _ => {}
        }
    }
    total
}

#[cfg(test)]
mod tests {
    use cargohold_contracts::{Value, json};

    use super::*;

    fn total(condition: &str, operator: &str, value_type: &str) -> f64 {
        let conditions = json!([{
            "fieldToUse": "amount",
            "condition": condition,
            "valueForCondition": "4",
            "operator": operator,
            "valueForOperator": "5",
            "valueType": value_type,
        }]);
        payment_total(10, conditions, json!({ "amount": "4" }))
    }

    #[test]
    fn conditions_change_the_price() {
        assert_eq!(payment_total(Value::Null, Value::Null, json!({})), 0.0);
        assert_eq!(payment_total(10, json!([]), json!({})), 10.0);
        assert_eq!(total("hasValue", "add", "static"), 15.0);
        assert_eq!(total("equals", "subtract", "static"), 5.0);
        assert_eq!(total("notEquals", "subtract", "static"), 10.0);
        assert_eq!(total("hasValue", "multiply", "valueOfField"), 40.0);
        assert_eq!(total("hasValue", "divide", "valueOfField"), 2.5);
    }
}
