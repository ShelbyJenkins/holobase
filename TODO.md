AI, LLMs, and coding agents are not to edit this file. It is for user notes.

- for user input, what other comp time safety can we provide?
- native types
    - chrono types as feature

- all documentation will be handwritten by a human. Thus, any edits by an LLM must either be subtractive or additive TODOS: stating what should be rewritten.
- break `holobase/crates/holobase-derive/src/lib.rs` into multiple files instead of a giant file
- rerun `z_code2prompt/prompts/validate-by-asserts.hbs` and implement any changes to reduce the burden of integration tests
- update and run `z_code2prompt/prompts/unit-tests-list.hbs` to reduce the number of unit/integration tests to a minimum
 

 
 


#[holobase]
struct Human {
    #[holobase(unique, 3)]
    email: String,

    #[holobase(many, 1)]
    created: u64,

    #[holobase(many, 2)]
    updated: u64,

    #[holobase(payload)]
    photo: Vec<u8>,
}