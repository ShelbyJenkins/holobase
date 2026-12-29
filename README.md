# Holobase

Holobase is a typed database layer over [redb](https://www.redb.org). Records and keys are ordinary Rust structs and enums. Tables, indexes, and the database are declared with macros and checked when compiling.

I built this after wiring up redb for the third time in a personal project. Each time it was the same choice: add SQLite as a dependency, or figure out cross-platform file persistence myself. It's for local apps that don't need SQL or a full database.

[Website](https://shelbyjenkins.github.io/holobase/) | [Documentation](https://docs.rs/holobase) | [crates.io](https://crates.io/crates/holobase)

```sh
cargo add holobase
```

```rust
use holobase::{database, holobase, record_table};

#[holobase]
pub struct Human {
    created: u64,
    email: String,
}

// The key, the record, the table and its version, and its indexes.
record_table!(u64, Human, pub Humans, 1, indexes(unique email, many created));

database! {
    pub AppDatabase<1> {
        humans: Humans<1>,
    }
}

fn example() -> Result<(), Box<dyn std::error::Error>> {
    let database = AppDatabase::open_or_create("app.redb")?;

    let human = Human {
        created: 10,
        email: "human@example.com".to_owned(),
    };
    database.write(|tx| tx.humans.insert(&1, &human))?;

    let read = database.read()?;
    if let Some((key, human)) = read.humans.email().get("human@example.com")? {
        // The record is not decoded. Only this field is read.
        println!("{} was created at {}", key.view(), human.view().created());
    }

    Ok(())
}
```

The reasons behind the design are in [docs/design](https://github.com/ShelbyJenkins/holobase/blob/main/docs/design/README.md).

Conditions in which it may panic

- Stored data is damaged.
- A database is opened with a list that has the same table twice. `database!` refuses such a list when compiling.
- A key or record is too large (2 GiB, or a text of 1 GiB in it) and the program is built with `panic = "abort"`.

Conditions in which a damaged file may end the program, which cannot be caught

- The program is built with `panic = "abort"`.
- redb panics again while it cleans up after a panic.
- redb follows a damaged page that points to itself until the stack is full.
- A damaged page number asks for up to 4 GiB of memory, and there is not enough.

`check_integrity` looks for damage in the whole file and reports it as an error. Opening a database does not look for it.

Holobase turns on rkyv's `unaligned` feature, and Cargo applies it to the whole program. A program that already saves its own data with rkyv 0.8 may misread that data once holobase is added.

Holobase follows [semantic versioning](https://semver.org). A new file format is a breaking change: the version of holobase and the format version stored in every file go up together. A file with another format version is refused, not misread.

Licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), whichever you prefer.
