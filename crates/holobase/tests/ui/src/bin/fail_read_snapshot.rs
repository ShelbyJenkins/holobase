use holobase::{database, holobase, record_table};

#[holobase]
struct Row {
    id: u64,
}

record_table!(u64, Row, Rows, 1, indexes(unique id));
record_table!(u64, Row, Others, 1);

database! {
    App<1> {
        rows: Rows<1>,
        others: Others<1>,
    }
}

fn mix(before: &mut AppRead, after: AppRead) {
    before.rows = after.rows;
}

fn reuse(database: App) {
    let _ = database.close();
    let _ = database.read();
}

fn main() {}
