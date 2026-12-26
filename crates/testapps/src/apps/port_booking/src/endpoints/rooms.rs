use cargohold::{
    Document, Error, Find, FindById, LocalApi, Req, Response, Result, Value, field,
    js::{Assign, Js, Prop, Query, Set, field_error, iso_date, pattern, run_async, time_of},
    json_response,
};
use http::StatusCode;

use crate::apps::port_booking::src::lib::time;

pub async fn free(req: Req) -> Result<Response> {
    let room = match run_async(async {
        Ok(req
            .cms
            .find_by_id(FindById::new("rooms", req.route_params.prop("id").to_id()).req(&req))
            .await?
            .to_json())
    })
    .await
    {
        Ok(value) => value,
        Err(_) => Some(Value::Null),
    };
    if !room.is_truthy() {
        return Err(Error::not_found(&req.i18n));
    }
    let day = req.uri.query_param("day");
    if !day.is_truthy() || !pattern!(r"^\d{4}-\d{2}-\d{2}$").test(&day) {
        return Err(Error::validation(
            &req.i18n,
            None,
            None,
            vec![field_error("day", "Use the form YYYY-MM-DD")],
        ));
    }
    let date = time_of(format!("{}T00:00:00", day.to_text()));
    let taken = req
        .cms
        .find(
            Find::new("bookings")
                .filter(
                    field("room")
                        .equals(room.prop("id").cloned())
                        .and(field("start").greater_than_equal(iso_date(date).to_json()))
                        .and(
                            field("start")
                                .less_than(iso_date(time_of(date + 86400000.0)).to_json()),
                        ),
                )
                .pagination(false)
                .sort("start"),
        )
        .await?;
    let starts = Set::new(
        taken
            .docs
            .iter()
            .map(|doc| doc.prop("start").cloned())
            .collect::<Value>(),
    );
    let slots = time::slots_of(
        date,
        room.prop("open").truthy_or("08:00").as_ref(),
        room.prop("close").truthy_or("18:00").as_ref(),
        None,
    );
    json_response(
        StatusCode::OK,
        &Document::new().with("room", room.prop("name")).with(
            "slots",
            slots.list().map(|items| {
                items
                    .iter()
                    .filter(|slot| !starts.contains(slot))
                    .cloned()
                    .collect::<Value>()
            }),
        ),
    )
}

// Not ported yet: src/endpoints/rooms.ts:38
//
// async (req) => {
//   if (!req.user || !req.user.roles?.includes('admin')) throw new Forbidden(req.t)
//   const rows: Record<string, unknown>[] = []
//   let page = 1
//   for (;;) {
//     const result = await req.payload.find({
//       collection: 'bookings',
//       limit: 500,
//       page,
//       depth: 1,
//       req,
//     })
//     rows.push(
//       ...result.docs.map(({ id, start, end, room, user }) => ({
//         id,
//         start,
//         end,
//         room: (room as any)?.name,
//         user: (user as any)?.email,
//       })),
//     )
//     if (!result.hasNextPage) break
//     page += 1
//   }
//   const csv = toCSV(rows, [
//     { key: 'id', title: 'ID' },
//     {
//       key: 'start',
//       title: 'Start',
//       format: (value) => String(value).slice(0, 16).replace('T', ' '),
//     },
//     { key: 'end', title: 'End' },
//     { key: 'room', title: 'Room' },
//     { key: 'user', title: 'User' },
//   ])
//   const name = `bookings-${new Date().toISOString().slice(0, 10)}.csv`
//   return new Response(csv, {
//     headers: {
//       'Content-Type': 'text/csv; charset=utf-8',
//       'Content-Disposition': `attachment; filename="${name}"`,
//     },
//   })
// }
pub fn export_bookings(_: Req) -> Result<Response> {
    Err(Error::not_implemented("src/endpoints/rooms.ts:38"))
}
