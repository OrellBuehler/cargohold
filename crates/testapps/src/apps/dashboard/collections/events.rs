use cargohold::{
    Collection, CollectionAdmin, date, group, number, relationship, select, text, textarea,
};

pub fn events() -> Collection {
    Collection::new("events")
        .admin(
            CollectionAdmin::new()
                .group("Dashboard Data")
                .use_as_title("title"),
        )
        .field(text("title").required())
        .field(textarea("description"))
        .field(date("startDate").required())
        .field(date("endDate"))
        .field(text("location"))
        .field(
            select(
                "type",
                [
                    ("meeting", "Meeting"),
                    ("conference", "Conference"),
                    ("workshop", "Workshop"),
                    ("webinar", "Webinar"),
                    ("other", "Other"),
                ],
            )
            .default_value("meeting")
            .required(),
        )
        .field(relationship("organizer", "users"))
        .field(
            select(
                "status",
                [
                    ("scheduled", "Scheduled"),
                    ("in-progress", "In Progress"),
                    ("completed", "Completed"),
                    ("cancelled", "Cancelled"),
                ],
            )
            .default_value("scheduled")
            .required(),
        )
        .field(
            group("details")
                .field(number("priority"))
                .field(text("room")),
        )
        .versions(false)
}
