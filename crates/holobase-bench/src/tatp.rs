//! Holobase Bench - TATP
//! ======================
//!
//! The Telecom Application Transaction Processing benchmark: the customer database of a
//! mobile network. It follows <https://tatpbenchmark.sourceforge.net/TATP_Description.pdf>,
//! with one client instead of ten. The time per transaction includes the rejected inserts.

use crate::{data::*, sqlite::*, store::*};
use holobase::{database, holobase, logical::TableErr, record_table};
use rusqlite::{ErrorCode, Row, params, params_from_iter, types::Value};
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    hint::black_box,
    path::Path,
};

/// Its key is `s_id`.
#[holobase]
#[derive(Hash)]
pub struct Subscriber {
    pub sub_nbr: String,
    pub bit: [bool; 10],
    pub hex: [u8; 10],
    pub byte2: [u8; 10],
    pub msc_location: u32,
    pub vlr_location: u32,
}

/// Its key is `s_id` and `ai_type`.
#[holobase]
#[derive(Hash)]
pub struct AccessInfo {
    pub data1: u8,
    pub data2: u8,
    pub data3: String,
    pub data4: String,
}

/// Its key is `s_id` and `sf_type`.
#[holobase]
#[derive(Hash)]
pub struct SpecialFacility {
    pub is_active: bool,
    pub error_cntrl: u8,
    pub data_a: u8,
    pub data_b: String,
}

/// Its key is `s_id`, `sf_type` and `start_time`.
#[holobase]
#[derive(Hash)]
pub struct CallForwarding {
    pub end_time: u8,
    pub numberx: String,
}

pub enum Transaction {
    GetSubscriberData {
        s_id: u32,
    },
    GetNewDestination {
        s_id: u32,
        sf_type: u8,
        start_time: u8,
        end_time: u8,
    },
    GetAccessData {
        s_id: u32,
        ai_type: u8,
    },
    UpdateSubscriberData {
        s_id: u32,
        bit_1: bool,
        sf_type: u8,
        data_a: u8,
    },
    UpdateLocation {
        sub_nbr: String,
        vlr_location: u32,
    },
    InsertCallForwarding {
        sub_nbr: String,
        sf_type: u8,
        start_time: u8,
        forwarding: CallForwarding,
    },
    DeleteCallForwarding {
        sub_nbr: String,
        sf_type: u8,
        start_time: u8,
    },
}

/// A kind of transaction: its share in percent, and how to make one for that many
/// subscribers.
pub type Kind = (u64, fn(&mut Rng, u64) -> Transaction);

impl Transaction {
    pub const GET_SUBSCRIBER_DATA: Kind = (35, |rng, rows| Self::GetSubscriberData {
        s_id: Self::s_id(rng, rows),
    });
    /// The description says that 23.9% of them find something, but its own rules give 15%.
    pub const GET_NEW_DESTINATION: Kind = (10, |rng, rows| Self::GetNewDestination {
        s_id: Self::s_id(rng, rows),
        sf_type: Self::type_1_to_4(rng),
        start_time: Self::start_time(rng),
        end_time: Self::end_time(rng),
    });
    pub const GET_ACCESS_DATA: Kind = (35, |rng, rows| Self::GetAccessData {
        s_id: Self::s_id(rng, rows),
        ai_type: Self::type_1_to_4(rng),
    });
    pub const UPDATE_SUBSCRIBER_DATA: Kind = (2, |rng, rows| Self::UpdateSubscriberData {
        s_id: Self::s_id(rng, rows),
        bit_1: rng.flip(),
        sf_type: Self::type_1_to_4(rng),
        data_a: rng.below(256) as u8,
    });
    pub const UPDATE_LOCATION: Kind = (14, |rng, rows| Self::UpdateLocation {
        sub_nbr: Self::sub_nbr(rng, rows),
        vlr_location: Subscriber::location(rng),
    });
    pub const INSERT_CALL_FORWARDING: Kind = (2, |rng, rows| Self::InsertCallForwarding {
        sub_nbr: Self::sub_nbr(rng, rows),
        sf_type: Self::type_1_to_4(rng),
        start_time: Self::start_time(rng),
        forwarding: CallForwarding {
            end_time: Self::end_time(rng),
            numberx: Subscriber::digits(1 + rng.below(rows)),
        },
    });
    pub const DELETE_CALL_FORWARDING: Kind = (2, |rng, rows| Self::DeleteCallForwarding {
        sub_nbr: Self::sub_nbr(rng, rows),
        sf_type: Self::type_1_to_4(rng),
        start_time: Self::start_time(rng),
    });

    pub const MIX: &'static [Kind] = &[
        Self::GET_SUBSCRIBER_DATA,
        Self::GET_NEW_DESTINATION,
        Self::GET_ACCESS_DATA,
        Self::UPDATE_SUBSCRIBER_DATA,
        Self::UPDATE_LOCATION,
        Self::INSERT_CALL_FORWARDING,
        Self::DELETE_CALL_FORWARDING,
    ];

    /// Makes transactions of these kinds, each as often as its share says.
    pub fn work(data: &Data, round: usize, kinds: &[Kind], operations: usize) -> Work<Self> {
        let total = kinds.iter().map(|(share, _)| share).sum();
        let rng = &mut Rng::new(total, round);
        let mut one = |_| {
            let mut at = rng.below(total);
            let mut kinds = kinds.iter();
            let make = loop {
                let (share, make) = kinds.next().unwrap();
                match at.checked_sub(*share) {
                    Some(rest) => at = rest,
                    None => break make,
                }
            };
            make(rng, data.rows)
        };
        let steps = Vec::from_iter((0..operations).map(&mut one));
        let writes = |step: &Self| {
            !matches!(
                step,
                Self::GetSubscriberData { .. }
                    | Self::GetNewDestination { .. }
                    | Self::GetAccessData { .. }
            )
        };

        Work {
            // As many rows are added as removed, so there is nothing to take back.
            undo: steps.iter().any(writes).then(Vec::new),
            operations,
            steps,
        }
    }

    /// Some subscribers come much more often than others.
    fn s_id(rng: &mut Rng, rows: u64) -> u32 {
        let limit = match rows {
            0..=1_000_000 => 65_535,
            1_000_001..=10_000_000 => 1_048_575,
            _ => 2_097_151,
        };

        ((rng.below(limit + 1) | (1 + rng.below(rows))) % rows + 1) as u32
    }

    fn sub_nbr(rng: &mut Rng, rows: u64) -> String {
        Subscriber::digits(Self::s_id(rng, rows).into())
    }

    fn type_1_to_4(rng: &mut Rng) -> u8 {
        1 + rng.below(4) as u8
    }

    fn start_time(rng: &mut Rng) -> u8 {
        rng.below(3) as u8 * 8
    }

    fn end_time(rng: &mut Rng) -> u8 {
        1 + rng.below(24) as u8
    }
}

/// A subscriber and their rows in the other tables.
struct Customer {
    s_id: u32,
    subscriber: Subscriber,
    access_infos: Vec<((u32, u8), AccessInfo)>,
    special_facilities: Vec<((u32, u8), SpecialFacility)>,
    call_forwardings: Vec<((u32, u8, u8), CallForwarding)>,
}

impl Customer {
    /// All of them, in random order.
    fn all(data: &Data) -> impl Iterator<Item = Self> {
        let mut rng = Rng::new(0, 0);

        data.shuffled
            .iter()
            .map(move |id| Self::new(*id as u32 + 1, &mut rng))
    }

    fn new(s_id: u32, rng: &mut Rng) -> Self {
        let mut customer = Self {
            s_id,
            subscriber: Subscriber::new(s_id, rng),
            access_infos: vec![],
            special_facilities: vec![],
            call_forwardings: vec![],
        };
        for ai_type in Self::some(rng, 1, [1, 2, 3, 4]) {
            let access_info = AccessInfo {
                data1: rng.below(256) as u8,
                data2: rng.below(256) as u8,
                data3: Self::letters(rng, 3),
                data4: Self::letters(rng, 5),
            };
            customer.access_infos.push(((s_id, ai_type), access_info));
        }
        for sf_type in Self::some(rng, 1, [1, 2, 3, 4]) {
            let special_facility = SpecialFacility {
                is_active: rng.below(100) < 85,
                error_cntrl: rng.below(256) as u8,
                data_a: rng.below(256) as u8,
                data_b: Self::letters(rng, 5),
            };
            let key = (s_id, sf_type);
            customer.special_facilities.push((key, special_facility));
            for start_time in Self::some(rng, 0, [0, 8, 16]) {
                let call_forwarding = CallForwarding {
                    end_time: start_time + 1 + rng.below(8) as u8,
                    numberx: Subscriber::digits(rng.below(1_000_000_000_000_000)),
                };
                let key = (s_id, sf_type, start_time);
                customer.call_forwardings.push((key, call_forwarding));
            }
        }

        customer
    }

    /// Takes at least `min` of the values, and every number of them equally often.
    fn some<const N: usize>(rng: &mut Rng, min: usize, mut values: [u8; N]) -> Vec<u8> {
        let count = min + rng.below((N - min + 1) as u64) as usize;
        for at in 0..count {
            values.swap(at, at + rng.below((N - at) as u64) as usize);
        }

        values[..count].to_vec()
    }

    fn letters(rng: &mut Rng, count: usize) -> String {
        (0..count)
            .map(|_| char::from(b'A' + rng.below(26) as u8))
            .collect()
    }
}

impl Subscriber {
    fn new(s_id: u32, rng: &mut Rng) -> Self {
        Self {
            sub_nbr: Self::digits(s_id.into()),
            bit: core::array::from_fn(|_| rng.flip()),
            hex: core::array::from_fn(|_| rng.below(16) as u8),
            byte2: core::array::from_fn(|_| rng.below(256) as u8),
            msc_location: Self::location(rng),
            vlr_location: Self::location(rng),
        }
    }

    fn location(rng: &mut Rng) -> u32 {
        1 + rng.below(u32::MAX.into()) as u32
    }

    fn digits(number: u64) -> String {
        format!("{number:015}")
    }

    /// The whole record is there, but only a little of it is needed to notice a wrong one.
    fn sum(self) -> u64 {
        let subscriber = black_box(self);

        u64::from(subscriber.vlr_location) + u64::from(subscriber.bit[0])
    }
}

impl AccessInfo {
    fn sum(self) -> u64 {
        let access_info = black_box(self);

        1 + u64::from(access_info.data1) + access_info.data4.len() as u64
    }
}

impl CallForwarding {
    fn sum(numberx: &str) -> u64 {
        1 + numberx.bytes().map(u64::from).sum::<u64>()
    }
}

record_table!(u32, Subscriber, pub Subscribers, 1, indexes(unique sub_nbr));
record_table!((u32, u8), AccessInfo, pub AccessInfos, 1);
record_table!((u32, u8), SpecialFacility, pub SpecialFacilities, 1);
record_table!((u32, u8, u8), CallForwarding, pub CallForwardings, 1);

database! {
    pub Tatp<1> {
        subscribers: Subscribers<1>,
        access_infos: AccessInfos<1>,
        special_facilities: SpecialFacilities<1>,
        call_forwardings: CallForwardings<1>,
    }
}

impl Tatp {
    /// Returns 1, or 0 if there was nothing to change. `change` drops its changes with
    /// `Err(None)`, because holobase also writes a commit without any to the disk.
    fn change(
        &self,
        change: impl FnOnce(&mut TatpWrite<'_>) -> Result<(), Option<TableErr>>,
    ) -> u64 {
        match self.write(change) {
            Ok(()) => 1,
            Err(None | Some(TableErr::KeyExists)) => 0,
            Err(Some(err)) => panic!("{err}"),
        }
    }

    fn run_one(&self, transaction: &Transaction) -> u64 {
        match transaction {
            Transaction::GetSubscriberData { s_id } => {
                let subscribers = &self.read().unwrap().subscribers;
                let subscriber = subscribers.get(s_id).unwrap().unwrap();
                subscriber.to_owned().sum()
            }
            Transaction::GetNewDestination {
                s_id,
                sf_type,
                start_time,
                end_time,
            } => {
                let read = self.read().unwrap();
                let facility = read.special_facilities.get(&(*s_id, *sf_type)).unwrap();
                if !facility.is_some_and(|facility| facility.view().is_active()) {
                    return 0;
                }
                let times = (*s_id, *sf_type, 0)..=(*s_id, *sf_type, *start_time);
                read.call_forwardings
                    .range(times)
                    .unwrap()
                    .map(|row| {
                        let forwarding = row.unwrap().1;
                        let forwarding = forwarding.view();
                        match *end_time < forwarding.end_time() {
                            true => CallForwarding::sum(forwarding.numberx()),
                            false => 0,
                        }
                    })
                    .sum()
            }
            Transaction::GetAccessData { s_id, ai_type } => {
                let access_infos = &self.read().unwrap().access_infos;
                let access_info = access_infos.get(&(*s_id, *ai_type)).unwrap();
                access_info.map_or(0, |found| found.to_owned().sum())
            }
            Transaction::UpdateSubscriberData {
                s_id,
                bit_1,
                sf_type,
                data_a,
            } => {
                self.change(|tx| {
                    // Does not write records that stay the same, as SQLite does not either.
                    let mut is_changed = false;
                    let mut subscriber = tx.subscribers.get(s_id)?.unwrap().to_owned();
                    if subscriber.bit[0] != *bit_1 {
                        subscriber.bit[0] = *bit_1;
                        tx.subscribers.replace(s_id, &subscriber)?;
                        is_changed = true;
                    }
                    let key = (*s_id, *sf_type);
                    let facility = tx.special_facilities.get(&key)?;
                    if let Some(mut facility) = facility.map(|found| found.to_owned())
                        && facility.data_a != *data_a
                    {
                        facility.data_a = *data_a;
                        tx.special_facilities.replace(&key, &facility)?;
                        is_changed = true;
                    }

                    if is_changed { Ok(()) } else { Err(None) }
                });
                1
            }
            Transaction::UpdateLocation {
                sub_nbr,
                vlr_location,
            } => self.change(|tx| {
                let subscriber = tx.subscribers.sub_nbr().get_owned(sub_nbr);
                let (s_id, mut subscriber) = subscriber.unwrap().unwrap();
                subscriber.vlr_location = *vlr_location;
                tx.subscribers.replace(&s_id, &subscriber)?;

                Ok(())
            }),
            Transaction::InsertCallForwarding {
                sub_nbr,
                sf_type,
                start_time,
                forwarding,
            } => self.change(|tx| {
                let s_id = tx.subscribers.sub_nbr().get_key(sub_nbr);
                let s_id = s_id.unwrap().unwrap().to_owned();
                let facilities = tx.special_facilities.range((s_id, 0)..=(s_id, u8::MAX))?;
                let sf_types = facilities.map(|row| row.unwrap().0.to_owned().1);
                if sf_types.filter(|other| other == sf_type).count() == 0 {
                    return Err(None);
                }
                tx.call_forwardings
                    .insert(&(s_id, *sf_type, *start_time), forwarding)?;

                Ok(())
            }),
            Transaction::DeleteCallForwarding {
                sub_nbr,
                sf_type,
                start_time,
            } => self.change(|tx| {
                let s_id = tx.subscribers.sub_nbr().get_key(sub_nbr);
                let s_id = s_id.unwrap().unwrap().to_owned();
                match tx.call_forwardings.remove(&(s_id, *sf_type, *start_time))? {
                    true => Ok(()),
                    false => Err(None),
                }
            }),
        }
    }
}

impl Runs<Transaction> for Tatp {
    fn load(dir: &Path, _: Setup, data: &Data) -> Self {
        let app = Self::create_new(dir.join("tatp.redb")).unwrap();
        app.write(|tx| {
            for customer in Customer::all(data) {
                tx.subscribers
                    .insert(&customer.s_id, &customer.subscriber)?;
                for (key, access_info) in &customer.access_infos {
                    tx.access_infos.insert(key, access_info)?;
                }
                for (key, special_facility) in &customer.special_facilities {
                    tx.special_facilities.insert(key, special_facility)?;
                }
                for (key, call_forwarding) in &customer.call_forwardings {
                    tx.call_forwardings.insert(key, call_forwarding)?;
                }
            }

            Ok::<_, TableErr>(())
        })
        .unwrap();

        app
    }

    fn run(&self, transactions: &[Transaction]) -> u64 {
        transactions.iter().map(|one| self.run_one(one)).sum()
    }

    fn settle(&self) {}

    fn hash(&self) -> u64 {
        let read = self.read().unwrap();
        let mut hasher = DefaultHasher::new();
        for row in read.subscribers.range(..).unwrap() {
            let (key, record) = row.unwrap();
            (key.to_owned(), record.to_owned()).hash(&mut hasher);
        }
        for row in read.subscribers.sub_nbr().range(..).unwrap() {
            row.unwrap().0.to_owned().hash(&mut hasher);
        }
        for row in read.access_infos.range(..).unwrap() {
            let (key, record) = row.unwrap();
            (key.to_owned(), record.to_owned()).hash(&mut hasher);
        }
        for row in read.special_facilities.range(..).unwrap() {
            let (key, record) = row.unwrap();
            (key.to_owned(), record.to_owned()).hash(&mut hasher);
        }
        for row in read.call_forwardings.range(..).unwrap() {
            let (key, record) = row.unwrap();
            (key.to_owned(), record.to_owned()).hash(&mut hasher);
        }

        hasher.finish()
    }
}

impl Subscriber {
    const TABLES: &'static str = "
        CREATE TABLE subscriber (
            s_id INTEGER PRIMARY KEY, sub_nbr TEXT NOT NULL UNIQUE,
            bit_1 INTEGER NOT NULL, bit_2 INTEGER NOT NULL, bit_3 INTEGER NOT NULL,
            bit_4 INTEGER NOT NULL, bit_5 INTEGER NOT NULL, bit_6 INTEGER NOT NULL,
            bit_7 INTEGER NOT NULL, bit_8 INTEGER NOT NULL, bit_9 INTEGER NOT NULL,
            bit_10 INTEGER NOT NULL,
            hex_1 INTEGER NOT NULL, hex_2 INTEGER NOT NULL, hex_3 INTEGER NOT NULL,
            hex_4 INTEGER NOT NULL, hex_5 INTEGER NOT NULL, hex_6 INTEGER NOT NULL,
            hex_7 INTEGER NOT NULL, hex_8 INTEGER NOT NULL, hex_9 INTEGER NOT NULL,
            hex_10 INTEGER NOT NULL,
            byte2_1 INTEGER NOT NULL, byte2_2 INTEGER NOT NULL, byte2_3 INTEGER NOT NULL,
            byte2_4 INTEGER NOT NULL, byte2_5 INTEGER NOT NULL, byte2_6 INTEGER NOT NULL,
            byte2_7 INTEGER NOT NULL, byte2_8 INTEGER NOT NULL, byte2_9 INTEGER NOT NULL,
            byte2_10 INTEGER NOT NULL,
            msc_location INTEGER NOT NULL, vlr_location INTEGER NOT NULL
        ) STRICT;
        CREATE TABLE access_info (
            s_id INTEGER NOT NULL REFERENCES subscriber, ai_type INTEGER NOT NULL,
            data1 INTEGER NOT NULL, data2 INTEGER NOT NULL, data3 TEXT NOT NULL,
            data4 TEXT NOT NULL, PRIMARY KEY (s_id, ai_type)
        ) STRICT, WITHOUT ROWID;
        CREATE TABLE special_facility (
            s_id INTEGER NOT NULL REFERENCES subscriber, sf_type INTEGER NOT NULL,
            is_active INTEGER NOT NULL, error_cntrl INTEGER NOT NULL,
            data_a INTEGER NOT NULL, data_b TEXT NOT NULL, PRIMARY KEY (s_id, sf_type)
        ) STRICT, WITHOUT ROWID;
        CREATE TABLE call_forwarding (
            s_id INTEGER NOT NULL, sf_type INTEGER NOT NULL, start_time INTEGER NOT NULL,
            end_time INTEGER NOT NULL, numberx TEXT NOT NULL,
            PRIMARY KEY (s_id, sf_type, start_time),
            FOREIGN KEY (s_id, sf_type) REFERENCES special_facility
        ) STRICT, WITHOUT ROWID;";

    fn from_row(row: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            sub_nbr: row.get(1)?,
            bit: core::array::from_fn(|at| row.get_unwrap(2 + at)),
            hex: core::array::from_fn(|at| row.get_unwrap(12 + at)),
            byte2: core::array::from_fn(|at| row.get_unwrap(22 + at)),
            msc_location: row.get(32)?,
            vlr_location: row.get(33)?,
        })
    }

    fn values(&self, s_id: u32) -> Vec<Value> {
        let mut values = vec![s_id.into(), self.sub_nbr.clone().into()];
        values.extend(self.bit.map(Value::from));
        values.extend(self.hex.map(Value::from));
        values.extend(self.byte2.map(Value::from));
        values.extend([self.msc_location.into(), self.vlr_location.into()]);

        values
    }
}

impl Runs<Transaction> for Sqlite {
    fn load(dir: &Path, setup: Setup, data: &Data) -> Self {
        let store = Self::new(dir, setup, 1);
        // Refuses to forward the calls of a facility that does not exist.
        store.set("foreign_keys", "1");
        store.connection.execute_batch(Subscriber::TABLES).unwrap();
        let mut subscriber = store.lookup(
            "INSERT INTO subscriber VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?,
             ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        );
        let mut access_info =
            store.lookup("INSERT INTO access_info VALUES (?1, ?2, ?3, ?4, ?5, ?6)");
        let mut special_facility =
            store.lookup("INSERT INTO special_facility VALUES (?1, ?2, ?3, ?4, ?5, ?6)");
        let mut call_forwarding =
            store.lookup("INSERT INTO call_forwarding VALUES (?1, ?2, ?3, ?4, ?5)");
        store.transaction("BEGIN IMMEDIATE", || {
            for customer in Customer::all(data) {
                let values = customer.subscriber.values(customer.s_id);
                subscriber.run(params_from_iter(values));
                for ((s_id, ai_type), row) in &customer.access_infos {
                    access_info.run(params![
                        s_id, ai_type, row.data1, row.data2, row.data3, row.data4
                    ]);
                }
                for ((s_id, sf_type), row) in &customer.special_facilities {
                    special_facility.run(params![
                        s_id,
                        sf_type,
                        row.is_active,
                        row.error_cntrl,
                        row.data_a,
                        row.data_b
                    ]);
                }
                for ((s_id, sf_type, start_time), row) in &customer.call_forwardings {
                    call_forwarding.run(params![
                        s_id,
                        sf_type,
                        start_time,
                        row.end_time,
                        row.numberx
                    ]);
                }
            }
        });
        drop((subscriber, access_info, special_facility, call_forwarding));
        store.finish_loading();

        store
    }

    fn run(&self, transactions: &[Transaction]) -> u64 {
        let mut begin = self.lookup("BEGIN IMMEDIATE");
        let mut commit = self.lookup("COMMIT");
        let mut rollback = self.lookup("ROLLBACK");
        let mut get_subscriber = self.lookup("SELECT * FROM subscriber WHERE s_id = ?1");
        let mut get_destination = self.lookup(
            "SELECT cf.numberx FROM special_facility AS sf, call_forwarding AS cf
             WHERE sf.s_id = ?1 AND sf.sf_type = ?2 AND sf.is_active = 1
             AND cf.s_id = sf.s_id AND cf.sf_type = sf.sf_type
             AND cf.start_time <= ?3 AND ?4 < cf.end_time",
        );
        let mut get_access = self.lookup(
            "SELECT data1, data2, data3, data4 FROM access_info WHERE s_id = ?1 AND ai_type = ?2",
        );
        let mut set_bit = self.lookup("UPDATE subscriber SET bit_1 = ?2 WHERE s_id = ?1");
        let mut set_data =
            self.lookup("UPDATE special_facility SET data_a = ?3 WHERE s_id = ?1 AND sf_type = ?2");
        let mut set_location =
            self.lookup("UPDATE subscriber SET vlr_location = ?2 WHERE sub_nbr = ?1");
        let mut get_id = self.lookup("SELECT s_id FROM subscriber WHERE sub_nbr = ?1");
        let mut get_types = self.lookup("SELECT sf_type FROM special_facility WHERE s_id = ?1");
        let mut insert = self.lookup("INSERT INTO call_forwarding VALUES (?1, ?2, ?3, ?4, ?5)");
        let mut delete = self.lookup(
            "DELETE FROM call_forwarding WHERE s_id = ?1 AND sf_type = ?2 AND start_time = ?3",
        );

        let run_one = |transaction: &Transaction| match transaction {
            Transaction::GetSubscriberData { s_id } => {
                get_subscriber.one([s_id], |row| Ok(Subscriber::from_row(row)?.sum()))
            }
            Transaction::GetNewDestination {
                s_id,
                sf_type,
                start_time,
                end_time,
            } => get_destination.each(params![s_id, sf_type, start_time, end_time], |row| {
                Ok(CallForwarding::sum(row.get_ref(0)?.as_str()?))
            }),
            Transaction::GetAccessData { s_id, ai_type } => {
                get_access.each(params![s_id, ai_type], |row| {
                    let access_info = AccessInfo {
                        data1: row.get(0)?,
                        data2: row.get(1)?,
                        data3: row.get(2)?,
                        data4: row.get(3)?,
                    };
                    Ok(access_info.sum())
                })
            }
            Transaction::UpdateSubscriberData {
                s_id,
                bit_1,
                sf_type,
                data_a,
            } => {
                begin.run([]);
                assert_eq!(set_bit.run(params![s_id, bit_1]), 1);
                set_data.run(params![s_id, sf_type, data_a]);
                commit.run([]);
                1
            }
            Transaction::UpdateLocation {
                sub_nbr,
                vlr_location,
            } => set_location.run(params![sub_nbr, vlr_location]) as u64,
            Transaction::InsertCallForwarding {
                sub_nbr,
                sf_type,
                start_time,
                forwarding,
            } => {
                begin.run([]);
                let s_id = get_id.one([sub_nbr], Self::number);
                let matches = get_types.each([s_id as i64], |row| {
                    Ok(u64::from(row.get::<_, u8>(0)? == *sf_type))
                });
                if matches == 0 {
                    rollback.run([]);
                    return 0;
                }
                let inserted = insert.statement.execute(params![
                    s_id as i64,
                    sf_type,
                    start_time,
                    forwarding.end_time,
                    forwarding.numberx
                ]);
                match inserted {
                    Ok(_) => commit.run([]),
                    Err(err) => {
                        let code = err.sqlite_error_code();
                        assert_eq!(code, Some(ErrorCode::ConstraintViolation));
                        rollback.run([]);
                        return 0;
                    }
                };
                1
            }
            Transaction::DeleteCallForwarding {
                sub_nbr,
                sf_type,
                start_time,
            } => {
                begin.run([]);
                let s_id = get_id.one([sub_nbr], Self::number);
                let deleted = delete.run(params![s_id as i64, sf_type, start_time]);
                commit.run([]);
                deleted as u64
            }
        };

        transactions.iter().map(run_one).sum()
    }

    fn settle(&self) {
        self.checkpoint("RESTART");
    }

    fn hash(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        self.scan("SELECT * FROM subscriber ORDER BY s_id")
            .each([], |row| {
                (row.get::<_, u32>(0)?, Subscriber::from_row(row)?).hash(&mut hasher);
                Ok(0)
            });
        self.scan("SELECT s_id FROM subscriber ORDER BY sub_nbr")
            .each([], |row| {
                row.get::<_, u32>(0)?.hash(&mut hasher);
                Ok(0)
            });
        self.scan("SELECT * FROM access_info ORDER BY s_id, ai_type")
            .each([], |row| {
                let access_info = AccessInfo {
                    data1: row.get(2)?,
                    data2: row.get(3)?,
                    data3: row.get(4)?,
                    data4: row.get(5)?,
                };
                let key: (u32, u8) = (row.get(0)?, row.get(1)?);
                (key, access_info).hash(&mut hasher);
                Ok(0)
            });
        self.scan("SELECT * FROM special_facility ORDER BY s_id, sf_type")
            .each([], |row| {
                let special_facility = SpecialFacility {
                    is_active: row.get(2)?,
                    error_cntrl: row.get(3)?,
                    data_a: row.get(4)?,
                    data_b: row.get(5)?,
                };
                let key: (u32, u8) = (row.get(0)?, row.get(1)?);
                (key, special_facility).hash(&mut hasher);
                Ok(0)
            });
        self.scan("SELECT * FROM call_forwarding ORDER BY s_id, sf_type, start_time")
            .each([], |row| {
                let call_forwarding = CallForwarding {
                    end_time: row.get(3)?,
                    numberx: row.get(4)?,
                };
                let key: (u32, u8, u8) = (row.get(0)?, row.get(1)?, row.get(2)?);
                (key, call_forwarding).hash(&mut hasher);
                Ok(0)
            });

        hasher.finish()
    }
}
