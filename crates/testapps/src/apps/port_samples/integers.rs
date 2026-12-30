use cargohold::{
    BeforeChangeArgs, Document, Result, Value,
    js::{
        Assign, Js, Prop, as_int_n, as_uint_n, big_add, big_divide, big_int, big_multiply,
        big_power, big_remainder, big_shift_left, big_shift_right, big_subtract, big_text, md5,
        read_big_int64_be, read_big_uint64_le, read_int16_le, read_int32_le, read_uint32_be, run,
        sha256,
    },
    json,
};

fn checksum(text: Option<&Value>) -> Result<i128> {
    let mut sum: i128 = 1469598103934665603;
    for at in 0..text.length().to_number().ceil() as i64 {
        sum ^= big_int(text.char_code_at(at))?;
        sum = as_uint_n(64, big_multiply(sum, 1099511628211)?)?;
    }
    Ok(sum)
}

fn lock_of(space: Option<&Value>, name: Option<&Value>) -> Result<i128> {
    let digest = sha256(format!("{}:{}", space.to_text(), name.to_text()));
    read_big_int64_be(&digest, 0.0)
}

fn parsed(value: Option<&Value>) -> i128 {
    match run(|| -> Result<_> { big_int(value) }) {
        Ok(value) => value,
        Err(error) => {
            if error.name == "SyntaxError" {
                -1
            } else {
                0
            }
        }
    }
}

pub fn integers_before_change(mut args: BeforeChangeArgs) -> Result<Option<Document>> {
    let value = big_add(5000000000, big_int(args.data.prop("items").length())?)?.to_string();
    args.data.assign("key", value);
    let value = big_text(checksum(args.data.prop("name"))?, 16);
    args.data.assign("sum", value);
    let value = as_int_n(64, checksum(args.data.prop("name"))?).to_string();
    args.data.assign("signed", value);
    let value = lock_of(Some(&json!(7)), args.data.prop("name"))?.to_string();
    args.data.assign("lock", value);
    let value = format!(
        "lock {}",
        lock_of(
            args.data.prop("items").length().to_json().as_ref(),
            args.data.prop("name")
        )?
    );
    args.data.assign("text", value);
    Ok(Some(args.data))
}

pub fn integers_before_change_2(mut args: BeforeChangeArgs) -> Result<Option<Document>> {
    let count = big_int(args.data.prop("items").length())?;
    args.data.assign("isMany", count > 1);
    args.data.assign("isOne", count == 1);
    args.data.assign("isNumber", false);
    args.data
        .assign("hasSome", if count != 0 { "some" } else { "none" });
    args.data.assign("hasNone", count == 0);
    args.data.assign("kind", "bigint");
    let value = f64::INFINITY > args.data.prop("items").length().to_number();
    args.data.assign("most", value);
    Ok(Some(args.data))
}

pub fn integers_before_change_3(mut args: BeforeChangeArgs) -> Result<Option<Document>> {
    let price = big_subtract(
        big_int(
            args.data
                .prop("items")
                .prop(0)
                .prop("price")
                .to_number()
                .trunc(),
        )?,
        3,
    )?;
    args.data.assign("half", big_divide(price, 2)?.to_string());
    args.data
        .assign("rest", big_remainder(price, 2)?.to_string());
    args.data
        .assign("power", format!("{}!", big_power(price, 3)?));
    args.data
        .assign("minus", big_subtract(0, price)?.to_string());
    args.data.assign("not", (!price).to_string());
    args.data
        .assign("left", big_shift_left(price, 70)?.to_string());
    args.data
        .assign("right", big_shift_right(price, 1)?.to_string());
    args.data.assign("bits", ((price & 6) | 8).to_string());
    args.data
        .assign("number", (big_multiply(price, 1000000000)? as f64) / 4.0);
    args.data.assign(
        "low",
        (if price < -5 {
            -5
        } else if price > 9223372036854775807 {
            9223372036854775806
        } else {
            price
        })
        .to_string(),
    );
    args.data.assign(
        "high",
        (if price < -1 {
            -1
        } else if price > 5 {
            4
        } else {
            price
        })
        .to_string(),
    );
    Ok(Some(args.data))
}

pub fn integers_before_change_4(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = args.data.prop("items").list().map(|items| {
        items
            .iter()
            .map(|item| Some(Value::from(parsed(item.prop("id")).to_string())))
            .collect::<Value>()
    });
    args.data.assign("parsed", value);
    args.data
        .assign("empty", parsed(Some(&Value::from(""))).to_string());
    args.data
        .assign("hex", parsed(Some(&Value::from(" 0xff "))).to_string());
    args.data
        .assign("isTrue", parsed(Some(&Value::from(true))).to_string());
    let value = parsed(Some(&Value::from(format!(
        "{}1.5",
        args.data.prop("name").to_text()
    ))))
    .to_string();
    args.data.assign("isWrong", value);
    args.data.assign("isMissing", parsed(None).to_string());
    Some(args.data)
}

pub fn integers_before_change_5(mut args: BeforeChangeArgs) -> Result<Option<Document>> {
    let value = big_divide(
        100,
        big_int(args.data.prop("items").length().to_number() - 1.0)?,
    )?
    .to_string();
    args.data.assign("share", value);
    Ok(Some(args.data))
}

pub fn integers_before_change_6(mut args: BeforeChangeArgs) -> Result<Option<Document>> {
    let value = big_int(args.data.prop("items").prop(0).prop("price"))?.to_string();
    args.data.assign("whole", value);
    Ok(Some(args.data))
}

pub fn integers_before_change_7(mut args: BeforeChangeArgs) -> Result<Option<Document>> {
    let bytes = md5(args.data.prop("name"));
    args.data.assign("first", read_uint32_be(&bytes, 0.0)?);
    let value = read_int16_le(&bytes, args.data.prop("items").length().to_number())?;
    args.data.assign("second", value);
    args.data
        .assign("third", read_big_uint64_le(&bytes, 4.0)?.to_string());
    args.data.assign("fourth", read_int32_le(&bytes, 0.0)?);
    Ok(Some(args.data))
}

pub fn integers_before_change_8(mut args: BeforeChangeArgs) -> Result<Option<Document>> {
    let value = read_big_int64_be(
        &md5(args.data.prop("name")),
        args.data.prop("items").length().to_number() * 3.0,
    )?
    .to_string();
    args.data.assign("outside", value);
    Ok(Some(args.data))
}

pub fn integers_before_change_9(mut args: BeforeChangeArgs) -> Result<Option<Document>> {
    let mut total: i128 = 0;
    let mut longest: i128 = 0;
    for item in args.data.prop("items").each().iter() {
        let length = big_int(item.prop("name").defined_or("").to_text().length())?;
        total = big_add(total, big_multiply(length, 10)?)?;
        if length > longest {
            longest = length;
        }
    }
    args.data.assign("total", total as f64);
    args.data.assign("longest", longest.to_string());
    Ok(Some(args.data))
}
