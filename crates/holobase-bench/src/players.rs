//! Holobase Bench - Players
//! =========================
//!
//! A record with lists and other records inside: the `Player` of `minecraft_savedata` in
//! <https://github.com/djkoloski/rust_serialization_benchmark> (MIT), with the same rules
//! for its values. SQLite has a table for each kind of list.

use crate::{data::*, sqlite::*, store::*};
use holobase::{database, holobase, logical::TableErr, record_table};
use rusqlite::{Row, params, types::FromSql};
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    hint::black_box,
    path::Path,
};

#[holobase]
#[derive(Clone, Copy, Debug)]
pub enum GameType {
    Survival,
    Creative,
    Adventure,
    Spectator,
}

#[holobase]
#[derive(Debug)]
pub struct Item {
    pub count: i8,
    pub slot: u8,
    pub id: String,
}

#[holobase]
#[derive(Debug)]
pub struct Abilities {
    pub walk_speed: f32,
    pub fly_speed: f32,
    pub may_fly: bool,
    pub flying: bool,
    pub invulnerable: bool,
    pub may_build: bool,
    pub instabuild: bool,
}

#[holobase]
#[derive(Debug)]
pub struct Entity {
    pub id: String,
    pub pos: (f64, f64, f64),
    pub motion: (f64, f64, f64),
    pub rotation: (f32, f32),
    pub fall_distance: f32,
    pub fire: u16,
    pub air: u16,
    pub on_ground: bool,
    pub no_gravity: bool,
    pub invulnerable: bool,
    pub portal_cooldown: i32,
    pub uuid: [u32; 4],
    pub custom_name: Option<String>,
    pub custom_name_visible: bool,
    pub silent: bool,
    pub glowing: bool,
}

#[holobase]
#[derive(Debug)]
pub struct RecipeBook {
    pub recipes: Vec<String>,
    pub to_be_displayed: Vec<String>,
    pub is_filtering_craftable: bool,
    pub is_gui_open: bool,
    pub is_furnace_filtering_craftable: bool,
    pub is_furnace_gui_open: bool,
    pub is_blasting_furnace_filtering_craftable: bool,
    pub is_blasting_furnace_gui_open: bool,
    pub is_smoker_filtering_craftable: bool,
    pub is_smoker_gui_open: bool,
}

#[holobase]
#[derive(Debug)]
pub struct Player {
    pub game_type: GameType,
    pub previous_game_type: GameType,
    pub score: i64,
    pub dimension: String,
    pub selected_item_slot: u32,
    pub selected_item: Item,
    pub spawn_dimension: Option<String>,
    pub spawn_x: i64,
    pub spawn_y: i64,
    pub spawn_z: i64,
    pub spawn_forced: Option<bool>,
    pub sleep_timer: u16,
    pub food_exhaustion_level: f32,
    pub food_saturation_level: f32,
    pub food_tick_timer: u32,
    pub xp_level: u32,
    pub xp_p: f32,
    pub xp_total: i32,
    pub xp_seed: i32,
    pub inventory: Vec<Item>,
    pub ender_items: Vec<Item>,
    pub abilities: Abilities,
    pub entered_nether_position: Option<(f64, f64, f64)>,
    pub root_vehicle: Option<([u32; 4], Entity)>,
    pub shoulder_entity_left: Option<Entity>,
    pub shoulder_entity_right: Option<Entity>,
    pub seen_credits: bool,
    pub recipe_book: RecipeBook,
}

/// Each does all of its players in one transaction.
pub enum Step {
    Insert(Vec<(u64, Player)>),
    Remove(Vec<u64>),
    Read(Vec<u64>),
    ReadGameType(Vec<u64>),
    /// Changes the fields that the original changes. The coordinates are other ones in each
    /// round, because SQLite does not write a page that stays the same.
    Respawn(Vec<u64>, i64),
}

impl Step {
    pub fn insert(data: &Data, round: usize, count: usize) -> Work<Self> {
        let rng = &mut Rng::new(1, round);
        let first = Player::count(data.rows);
        let ids = first..first + count as u64;

        Work {
            steps: vec![Self::Insert(
                ids.clone().map(|id| (id, Player::new(rng))).collect(),
            )],
            operations: count,
            undo: Some(vec![Self::Remove(ids.collect())]),
        }
    }

    pub fn read(data: &Data, round: usize, count: usize) -> Work<Self> {
        Work {
            steps: vec![Self::Read(Self::ids(data, round, count))],
            operations: count,
            undo: None,
        }
    }

    pub fn read_game_type(data: &Data, round: usize, count: usize) -> Work<Self> {
        Work {
            steps: vec![Self::ReadGameType(Self::ids(data, round, count))],
            operations: count,
            undo: None,
        }
    }

    pub fn respawn(data: &Data, round: usize, count: usize) -> Work<Self> {
        // Updating the same player twice would leave the coordinates unchanged.
        let mut ids = Vec::from_iter(0..Player::count(data.rows));
        assert!(count <= ids.len());
        Rng::new(2, round).shuffle(&mut ids);
        ids.truncate(count);

        Work {
            steps: vec![Self::Respawn(ids, round as i64)],
            operations: count,
            undo: Some(vec![]),
        }
    }

    fn ids(data: &Data, round: usize, count: usize) -> Vec<u64> {
        let ids = data.ids(round, count).iter();

        ids.map(|id| id % Player::count(data.rows)).collect()
    }
}

impl GameType {
    const ALL: [Self; 4] = [
        Self::Survival,
        Self::Creative,
        Self::Adventure,
        Self::Spectator,
    ];

    fn new(rng: &mut Rng) -> Self {
        Self::ALL[rng.below(4) as usize]
    }
}

impl Item {
    const IDS: [&'static str; 8] = [
        "dirt",
        "stone",
        "pickaxe",
        "sand",
        "gravel",
        "shovel",
        "chestplate",
        "steak",
    ];

    fn new(rng: &mut Rng) -> Self {
        Self {
            count: rng.bits() as i8,
            slot: rng.bits() as u8,
            id: Player::one_of(rng, &Self::IDS),
        }
    }

    /// Up to one less than `end`.
    fn list(rng: &mut Rng, end: u64) -> Vec<Self> {
        (0..rng.below(end)).map(|_| Self::new(rng)).collect()
    }
}

impl Abilities {
    fn new(rng: &mut Rng) -> Self {
        Self {
            walk_speed: rng.fraction() as f32,
            fly_speed: rng.fraction() as f32,
            may_fly: rng.flip(),
            flying: rng.flip(),
            invulnerable: rng.flip(),
            may_build: rng.flip(),
            instabuild: rng.flip(),
        }
    }
}

impl Entity {
    const IDS: [&'static str; 8] = [
        "cow", "sheep", "zombie", "skeleton", "spider", "creeper", "parrot", "bee",
    ];
    const CUSTOM_NAMES: [&'static str; 8] = [
        "rainbow", "princess", "steve", "johnny", "missy", "coward", "fairy", "howard",
    ];

    fn new(rng: &mut Rng) -> Self {
        Self {
            id: Player::one_of(rng, &Self::IDS),
            pos: (rng.fraction(), rng.fraction(), rng.fraction()),
            motion: (rng.fraction(), rng.fraction(), rng.fraction()),
            rotation: (rng.fraction() as f32, rng.fraction() as f32),
            fall_distance: rng.fraction() as f32,
            fire: rng.bits() as u16,
            air: rng.bits() as u16,
            on_ground: rng.flip(),
            no_gravity: rng.flip(),
            invulnerable: rng.flip(),
            portal_cooldown: rng.bits() as i32,
            uuid: core::array::from_fn(|_| rng.bits() as u32),
            custom_name: rng.flip().then(|| Player::one_of(rng, &Self::CUSTOM_NAMES)),
            custom_name_visible: rng.flip(),
            silent: rng.flip(),
            glowing: rng.flip(),
        }
    }
}

impl RecipeBook {
    const RECIPES: [&'static str; 8] = [
        "pickaxe",
        "torch",
        "bow",
        "crafting table",
        "furnace",
        "shears",
        "arrow",
        "tnt",
    ];

    fn new(rng: &mut Rng) -> Self {
        Self {
            recipes: Self::list(rng, 30),
            to_be_displayed: Self::list(rng, 10),
            is_filtering_craftable: rng.flip(),
            is_gui_open: rng.flip(),
            is_furnace_filtering_craftable: rng.flip(),
            is_furnace_gui_open: rng.flip(),
            is_blasting_furnace_filtering_craftable: rng.flip(),
            is_blasting_furnace_gui_open: rng.flip(),
            is_smoker_filtering_craftable: rng.flip(),
            is_smoker_gui_open: rng.flip(),
        }
    }

    fn list(rng: &mut Rng, end: u64) -> Vec<String> {
        (0..rng.below(end))
            .map(|_| Player::one_of(rng, &Self::RECIPES))
            .collect()
    }
}

impl Player {
    const DIMENSIONS: [&'static str; 3] = ["overworld", "nether", "end"];

    /// One needs about 50 rows in SQLite.
    pub fn count(rows: u64) -> u64 {
        rows / 10
    }

    fn all(data: &Data) -> impl Iterator<Item = (u64, Self)> {
        let mut rng = Rng::new(0, 0);

        (0..Self::count(data.rows)).map(move |id| (id, Self::new(&mut rng)))
    }

    fn new(rng: &mut Rng) -> Self {
        Self {
            game_type: GameType::new(rng),
            previous_game_type: GameType::new(rng),
            score: rng.bits() as i64,
            dimension: Self::one_of(rng, &Self::DIMENSIONS),
            selected_item_slot: rng.bits() as u32,
            selected_item: Item::new(rng),
            spawn_dimension: rng.flip().then(|| Self::one_of(rng, &Self::DIMENSIONS)),
            spawn_x: rng.bits() as i64,
            spawn_y: rng.bits() as i64,
            spawn_z: rng.bits() as i64,
            spawn_forced: rng.flip().then(|| rng.flip()),
            sleep_timer: rng.bits() as u16,
            food_exhaustion_level: rng.fraction() as f32,
            food_saturation_level: rng.fraction() as f32,
            food_tick_timer: rng.bits() as u32,
            xp_level: rng.bits() as u32,
            xp_p: rng.fraction() as f32,
            xp_total: rng.bits() as i32,
            xp_seed: rng.bits() as i32,
            inventory: Item::list(rng, 40),
            ender_items: Item::list(rng, 27),
            abilities: Abilities::new(rng),
            entered_nether_position: rng
                .flip()
                .then(|| (rng.fraction(), rng.fraction(), rng.fraction())),
            root_vehicle: rng.flip().then(|| {
                let uuid = core::array::from_fn(|_| rng.bits() as u32);
                (uuid, Entity::new(rng))
            }),
            shoulder_entity_left: rng.flip().then(|| Entity::new(rng)),
            shoulder_entity_right: rng.flip().then(|| Entity::new(rng)),
            seen_credits: rng.flip(),
            recipe_book: RecipeBook::new(rng),
        }
    }

    fn one_of(rng: &mut Rng, texts: &[&str]) -> String {
        texts[rng.below(texts.len() as u64) as usize].to_owned()
    }

    /// The whole player is there, but only a little of it is needed to notice a wrong one.
    fn sum(self) -> u64 {
        let player = black_box(self);
        let lists = [&player.inventory, &player.ender_items].map(Vec::len);
        let recipes = player.recipe_book.recipes.len();

        (lists[0] + 100 * lists[1] + 10_000 * recipes) as u64 + u64::from(player.xp_level)
    }
}

record_table!(u64, Player, pub PlayerTable, 1);

database! {
    pub Players<1> {
        players: PlayerTable<1>,
    }
}

impl Players {
    fn run_one(&self, step: &Step) -> u64 {
        match step {
            Step::Insert(players) => {
                self.write(|tx| {
                    let mut players = players.iter();
                    players.try_for_each(|(id, player)| tx.players.insert(id, player))
                })
                .unwrap();
                0
            }
            Step::Remove(ids) => {
                self.write(|tx| {
                    ids.iter()
                        .try_for_each(|id| tx.players.remove(id).map(|had| assert!(had)))
                })
                .unwrap();
                0
            }
            Step::Read(ids) => {
                let players = &self.read().unwrap().players;
                let player = |id| players.get(id).unwrap().unwrap().to_owned();
                ids.iter().map(|id| player(id).sum()).sum()
            }
            Step::ReadGameType(ids) => {
                let players = &self.read().unwrap().players;
                let game_type = |id| {
                    let player = players.get(id).unwrap().unwrap();
                    match player.view().game_type() {
                        ArchivedGameType::Survival => 0,
                        ArchivedGameType::Creative => 1,
                        ArchivedGameType::Adventure => 2,
                        ArchivedGameType::Spectator => 3,
                    }
                };
                ids.iter().map(game_type).sum()
            }
            Step::Respawn(ids, place) => {
                self.write(|tx| {
                    for id in ids {
                        let mut player = tx.players.get(id)?.unwrap().to_owned();
                        player.game_type = GameType::Survival;
                        player.spawn_x = *place;
                        player.spawn_y = *place;
                        player.spawn_z = *place;
                        assert!(tx.players.replace(id, &player)?);
                    }

                    Ok::<_, TableErr>(())
                })
                .unwrap();
                0
            }
        }
    }
}

impl Runs<Step> for Players {
    fn load(dir: &Path, _: Setup, data: &Data) -> Self {
        let app = Self::create_new(dir.join("players.redb")).unwrap();
        app.write(|tx| {
            Player::all(data).try_for_each(|(id, player)| tx.players.insert(&id, &player))
        })
        .unwrap();

        app
    }

    fn run(&self, steps: &[Step]) -> u64 {
        steps.iter().map(|step| self.run_one(step)).sum()
    }

    fn settle(&self) {}

    fn hash(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        for row in self.read().unwrap().players.range(..).unwrap() {
            let (id, player) = row.unwrap();
            let player = player.to_owned();
            // Floats have no hash.
            (id.to_owned(), format!("{player:?}")).hash(&mut hasher);
        }

        hasher.finish()
    }
}

/// The columns of a row, one after the other.
struct Columns<'row> {
    row: &'row Row<'row>,
    at: usize,
}

impl Columns<'_> {
    fn next<T: FromSql>(&mut self) -> T {
        self.at += 1;

        self.row.get_unwrap(self.at - 1)
    }

    fn position(&mut self) -> Option<(f64, f64, f64)> {
        let [x, y, z] = core::array::from_fn(|_| self.next::<Option<_>>());

        Some((x?, y?, z?))
    }

    fn uuid(&mut self) -> Option<[u32; 4]> {
        let bytes: [u8; 16] = self.next::<Option<_>>()?;
        let parts = bytes.as_chunks().0;

        Some(core::array::from_fn(|at| u32::from_le_bytes(parts[at])))
    }
}

impl Entity {
    fn from_columns(columns: &mut Columns<'_>) -> Self {
        Self {
            id: columns.next(),
            pos: columns.position().unwrap(),
            motion: columns.position().unwrap(),
            rotation: (columns.next(), columns.next()),
            fall_distance: columns.next(),
            fire: columns.next(),
            air: columns.next(),
            on_ground: columns.next(),
            no_gravity: columns.next(),
            invulnerable: columns.next(),
            portal_cooldown: columns.next(),
            uuid: columns.uuid().unwrap(),
            custom_name: columns.next(),
            custom_name_visible: columns.next(),
            silent: columns.next(),
            glowing: columns.next(),
        }
    }
}

impl Player {
    /// `list` is 0 for the first list of its kind and 1 for the second. `role` is 0 for the
    /// vehicle, and 1 and 2 for the shoulders.
    const TABLES: &'static str = "
        CREATE TABLE players (
            id INTEGER PRIMARY KEY, game_type INTEGER NOT NULL,
            previous_game_type INTEGER NOT NULL, score INTEGER NOT NULL,
            dimension TEXT NOT NULL, selected_item_slot INTEGER NOT NULL,
            selected_item_count INTEGER NOT NULL, selected_item_place INTEGER NOT NULL,
            selected_item_id TEXT NOT NULL, spawn_dimension TEXT, spawn_x INTEGER NOT NULL,
            spawn_y INTEGER NOT NULL, spawn_z INTEGER NOT NULL, spawn_forced INTEGER,
            sleep_timer INTEGER NOT NULL, food_exhaustion_level REAL NOT NULL,
            food_saturation_level REAL NOT NULL, food_tick_timer INTEGER NOT NULL,
            xp_level INTEGER NOT NULL, xp_p REAL NOT NULL, xp_total INTEGER NOT NULL,
            xp_seed INTEGER NOT NULL, walk_speed REAL NOT NULL, fly_speed REAL NOT NULL,
            may_fly INTEGER NOT NULL, flying INTEGER NOT NULL, invulnerable INTEGER NOT NULL,
            may_build INTEGER NOT NULL, instabuild INTEGER NOT NULL, nether_x REAL,
            nether_y REAL, nether_z REAL, vehicle_uuid BLOB, seen_credits INTEGER NOT NULL,
            is_filtering_craftable INTEGER NOT NULL, is_gui_open INTEGER NOT NULL,
            is_furnace_filtering_craftable INTEGER NOT NULL,
            is_furnace_gui_open INTEGER NOT NULL,
            is_blasting_furnace_filtering_craftable INTEGER NOT NULL,
            is_blasting_furnace_gui_open INTEGER NOT NULL,
            is_smoker_filtering_craftable INTEGER NOT NULL,
            is_smoker_gui_open INTEGER NOT NULL
        ) STRICT;
        CREATE TABLE items (
            player INTEGER NOT NULL, list INTEGER NOT NULL, position INTEGER NOT NULL,
            count INTEGER NOT NULL, slot INTEGER NOT NULL, id TEXT NOT NULL,
            PRIMARY KEY (player, list, position)
        ) STRICT, WITHOUT ROWID;
        CREATE TABLE recipes (
            player INTEGER NOT NULL, list INTEGER NOT NULL, position INTEGER NOT NULL,
            id TEXT NOT NULL, PRIMARY KEY (player, list, position)
        ) STRICT, WITHOUT ROWID;
        CREATE TABLE entities (
            player INTEGER NOT NULL, role INTEGER NOT NULL, id TEXT NOT NULL,
            pos_x REAL NOT NULL, pos_y REAL NOT NULL, pos_z REAL NOT NULL,
            motion_x REAL NOT NULL, motion_y REAL NOT NULL, motion_z REAL NOT NULL,
            rotation_x REAL NOT NULL, rotation_y REAL NOT NULL, fall_distance REAL NOT NULL,
            fire INTEGER NOT NULL, air INTEGER NOT NULL, on_ground INTEGER NOT NULL,
            no_gravity INTEGER NOT NULL, invulnerable INTEGER NOT NULL,
            portal_cooldown INTEGER NOT NULL, uuid BLOB NOT NULL, custom_name TEXT,
            custom_name_visible INTEGER NOT NULL, silent INTEGER NOT NULL,
            glowing INTEGER NOT NULL, PRIMARY KEY (player, role)
        ) STRICT, WITHOUT ROWID;";

    /// Without its lists and entities.
    fn from_row(row: &Row<'_>) -> (Self, Option<[u32; 4]>) {
        // After the id.
        let columns = &mut Columns { row, at: 1 };
        let mut game_type = || GameType::ALL[columns.next::<u8>() as usize];
        let (game_type, previous_game_type) = (game_type(), game_type());
        let mut player = Self {
            game_type,
            previous_game_type,
            score: columns.next(),
            dimension: columns.next(),
            selected_item_slot: columns.next(),
            selected_item: Item {
                count: columns.next(),
                slot: columns.next(),
                id: columns.next(),
            },
            spawn_dimension: columns.next(),
            spawn_x: columns.next(),
            spawn_y: columns.next(),
            spawn_z: columns.next(),
            spawn_forced: columns.next(),
            sleep_timer: columns.next(),
            food_exhaustion_level: columns.next(),
            food_saturation_level: columns.next(),
            food_tick_timer: columns.next(),
            xp_level: columns.next(),
            xp_p: columns.next(),
            xp_total: columns.next(),
            xp_seed: columns.next(),
            inventory: vec![],
            ender_items: vec![],
            abilities: Abilities {
                walk_speed: columns.next(),
                fly_speed: columns.next(),
                may_fly: columns.next(),
                flying: columns.next(),
                invulnerable: columns.next(),
                may_build: columns.next(),
                instabuild: columns.next(),
            },
            entered_nether_position: columns.position(),
            root_vehicle: None,
            shoulder_entity_left: None,
            shoulder_entity_right: None,
            seen_credits: false,
            recipe_book: RecipeBook {
                recipes: vec![],
                to_be_displayed: vec![],
                is_filtering_craftable: false,
                is_gui_open: false,
                is_furnace_filtering_craftable: false,
                is_furnace_gui_open: false,
                is_blasting_furnace_filtering_craftable: false,
                is_blasting_furnace_gui_open: false,
                is_smoker_filtering_craftable: false,
                is_smoker_gui_open: false,
            },
        };
        let vehicle = columns.uuid();
        player.seen_credits = columns.next();
        let book = &mut player.recipe_book;
        book.is_filtering_craftable = columns.next();
        book.is_gui_open = columns.next();
        book.is_furnace_filtering_craftable = columns.next();
        book.is_furnace_gui_open = columns.next();
        book.is_blasting_furnace_filtering_craftable = columns.next();
        book.is_blasting_furnace_gui_open = columns.next();
        book.is_smoker_filtering_craftable = columns.next();
        book.is_smoker_gui_open = columns.next();

        (player, vehicle)
    }
}

/// The statements that insert a player.
struct Insert<'connection> {
    player: Statement<'connection>,
    item: Statement<'connection>,
    recipe: Statement<'connection>,
    entity: Statement<'connection>,
}

impl<'connection> Insert<'connection> {
    fn new(store: &'connection Sqlite) -> Self {
        Self {
            player: store.lookup(
                "INSERT INTO players VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?,
                 ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            ),
            item: store.lookup("INSERT INTO items VALUES (?1, ?2, ?3, ?4, ?5, ?6)"),
            recipe: store.lookup("INSERT INTO recipes VALUES (?1, ?2, ?3, ?4)"),
            entity: store.lookup(
                "INSERT INTO entities VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?,
                 ?, ?, ?, ?, ?, ?)",
            ),
        }
    }

    fn run(&mut self, id: u64, player: &Player) {
        let id = id as i64;
        let nether = player.entered_nether_position;
        let vehicle = player.root_vehicle.as_ref();
        let (abilities, book) = (&player.abilities, &player.recipe_book);
        self.player.run(params![
            id,
            player.game_type as u8,
            player.previous_game_type as u8,
            player.score,
            player.dimension,
            player.selected_item_slot,
            player.selected_item.count,
            player.selected_item.slot,
            player.selected_item.id,
            player.spawn_dimension,
            player.spawn_x,
            player.spawn_y,
            player.spawn_z,
            player.spawn_forced,
            player.sleep_timer,
            player.food_exhaustion_level,
            player.food_saturation_level,
            player.food_tick_timer,
            player.xp_level,
            player.xp_p,
            player.xp_total,
            player.xp_seed,
            abilities.walk_speed,
            abilities.fly_speed,
            abilities.may_fly,
            abilities.flying,
            abilities.invulnerable,
            abilities.may_build,
            abilities.instabuild,
            nether.map(|position| position.0),
            nether.map(|position| position.1),
            nether.map(|position| position.2),
            vehicle.map(|(uuid, _)| Self::uuid(uuid)),
            player.seen_credits,
            book.is_filtering_craftable,
            book.is_gui_open,
            book.is_furnace_filtering_craftable,
            book.is_furnace_gui_open,
            book.is_blasting_furnace_filtering_craftable,
            book.is_blasting_furnace_gui_open,
            book.is_smoker_filtering_craftable,
            book.is_smoker_gui_open,
        ]);
        for (list, items) in [&player.inventory, &player.ender_items].iter().enumerate() {
            for (position, item) in items.iter().enumerate() {
                self.item.run(params![
                    id,
                    list as i64,
                    position as i64,
                    item.count,
                    item.slot,
                    item.id
                ]);
            }
        }
        for (list, recipes) in [&book.recipes, &book.to_be_displayed].iter().enumerate() {
            for (position, recipe) in recipes.iter().enumerate() {
                self.recipe
                    .run(params![id, list as i64, position as i64, recipe]);
            }
        }
        let entities = [
            vehicle.map(|(_, entity)| entity),
            player.shoulder_entity_left.as_ref(),
            player.shoulder_entity_right.as_ref(),
        ];
        for (role, entity) in entities.iter().enumerate() {
            let Some(entity) = entity else { continue };
            self.entity.run(params![
                id,
                role as i64,
                entity.id,
                entity.pos.0,
                entity.pos.1,
                entity.pos.2,
                entity.motion.0,
                entity.motion.1,
                entity.motion.2,
                entity.rotation.0,
                entity.rotation.1,
                entity.fall_distance,
                entity.fire,
                entity.air,
                entity.on_ground,
                entity.no_gravity,
                entity.invulnerable,
                entity.portal_cooldown,
                Self::uuid(&entity.uuid),
                entity.custom_name,
                entity.custom_name_visible,
                entity.silent,
                entity.glowing,
            ]);
        }
    }

    fn uuid(parts: &[u32; 4]) -> [u8; 16] {
        core::array::from_fn(|at| parts[at / 4].to_le_bytes()[at % 4])
    }
}

/// The statements that read a player.
struct Get<'connection> {
    player: Statement<'connection>,
    items: Statement<'connection>,
    recipes: Statement<'connection>,
    entities: Statement<'connection>,
}

impl<'connection> Get<'connection> {
    fn new(store: &'connection Sqlite) -> Self {
        Self {
            player: store.lookup("SELECT * FROM players WHERE id = ?1"),
            items: store.lookup(
                "SELECT list, count, slot, id FROM items WHERE player = ?1
                 ORDER BY list, position",
            ),
            recipes: store
                .lookup("SELECT list, id FROM recipes WHERE player = ?1 ORDER BY list, position"),
            entities: store.lookup("SELECT * FROM entities WHERE player = ?1 ORDER BY role"),
        }
    }

    fn run(&mut self, id: u64) -> Player {
        let id = id as i64;
        let mut player = None;
        self.player.each([id], |row| {
            player = Some(Player::from_row(row));
            Ok(0)
        });
        let (mut player, mut vehicle) = player.unwrap();
        self.items.each([id], |row| {
            let list = match row.get::<_, u8>(0)? {
                0 => &mut player.inventory,
                _ => &mut player.ender_items,
            };
            list.push(Item {
                count: row.get(1)?,
                slot: row.get(2)?,
                id: row.get(3)?,
            });
            Ok(0)
        });
        self.recipes.each([id], |row| {
            let list = match row.get::<_, u8>(0)? {
                0 => &mut player.recipe_book.recipes,
                _ => &mut player.recipe_book.to_be_displayed,
            };
            list.push(row.get(1)?);
            Ok(0)
        });
        self.entities.each([id], |row| {
            // After the player and the role.
            let entity = Entity::from_columns(&mut Columns { row, at: 2 });
            match row.get::<_, u8>(1)? {
                0 => player.root_vehicle = Some((vehicle.take().unwrap(), entity)),
                1 => player.shoulder_entity_left = Some(entity),
                _ => player.shoulder_entity_right = Some(entity),
            }
            Ok(0)
        });

        player
    }
}

impl Runs<Step> for Sqlite {
    fn load(dir: &Path, setup: Setup, data: &Data) -> Self {
        let store = Self::new(dir, setup, 1);
        store.connection.execute_batch(Player::TABLES).unwrap();
        let mut insert = Insert::new(&store);
        store.transaction("BEGIN IMMEDIATE", || {
            Player::all(data).for_each(|(id, player)| insert.run(id, &player))
        });
        drop(insert);
        store.finish_loading();

        store
    }

    fn run(&self, steps: &[Step]) -> u64 {
        let run_one = |step: &Step| match step {
            Step::Insert(players) => {
                let mut insert = Insert::new(self);
                self.transaction("BEGIN IMMEDIATE", || {
                    players
                        .iter()
                        .for_each(|(id, player)| insert.run(*id, player))
                });
                0
            }
            Step::Remove(ids) => {
                let mut deletes = [
                    "DELETE FROM players WHERE id = ?1",
                    "DELETE FROM items WHERE player = ?1",
                    "DELETE FROM recipes WHERE player = ?1",
                    "DELETE FROM entities WHERE player = ?1",
                ]
                .map(|sql| self.lookup(sql));
                self.transaction("BEGIN IMMEDIATE", || {
                    for id in ids {
                        for delete in &mut deletes {
                            delete.run([*id as i64]);
                        }
                    }
                });
                0
            }
            Step::Read(ids) => {
                let mut get = Get::new(self);
                self.transaction("BEGIN", || ids.iter().map(|id| get.run(*id).sum()).sum())
            }
            Step::ReadGameType(ids) => {
                let mut game_type = self.lookup("SELECT game_type FROM players WHERE id = ?1");
                self.transaction("BEGIN", || {
                    ids.iter()
                        .map(|id| game_type.one([*id as i64], Self::number))
                        .sum()
                })
            }
            Step::Respawn(ids, place) => {
                let mut respawn = self.lookup(
                    "UPDATE players SET game_type = 0, spawn_x = ?2, spawn_y = ?2, spawn_z = ?2
                     WHERE id = ?1",
                );
                self.transaction("BEGIN IMMEDIATE", || {
                    ids.iter()
                        .for_each(|id| assert_eq!(respawn.run([*id as i64, *place]), 1))
                });
                0
            }
        };

        steps.iter().map(run_one).sum()
    }

    fn settle(&self) {
        self.checkpoint("RESTART");
    }

    fn hash(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        let mut get = Get::new(self);
        self.scan("SELECT id FROM players ORDER BY id")
            .each([], |row| {
                let id = Self::number(row)?;
                (id, format!("{:?}", get.run(id))).hash(&mut hasher);
                Ok(0)
            });

        hasher.finish()
    }
}
