# Key and value storage identity

A key or value storage identity describes the persistent byte shape of a key or value payload. It is generated at compile time from the payload’s declared structure and serialization encoding.

Storage identity is not versioned, manually named, or derived from Rust type names. 

The type names in the code can be renamed and still produce the same identity.

## Reusable

The same key or value storage identity may be used by more than one table.

## Physical storage

Key and value storage identities are included in the storage engine’s declared identifiers using redb’s `type_name` definition.

## Variants

A storage identity has three variants.

### Natively supported types

For a natively supported payload, the type itself is the storage identity because its byte representation is fixed by definition.

```text
<type>
```

Example for `u8`:

```text
u8
```

### Newtypes of native types

For a newtype wrapper around a native payload, the identity reports the inner native identity with a newtype marker. The marker distinguishes the wrapper from the bare inner type even when the bytes are identical.

```text
<type>-newtype
```

Example for `MyType(u8)`:

```text
u8-newtype
```

### Encoded types

For a non-native encoded payload, the fingerprint identifies the serialized schema, and the encoding identity identifies the codec that produced the bytes.

```text
<fingerprint>-<encoding>
```

The same logical key or value schema may be stored using more than one encoding.

```text
123a-rkyv
```

```text
123a-serde_json
```

### Fingerprinting of encoded types

A fingerprint is a truncated hash of the payload’s serialized schema. It is derived from the payload’s declared persistent structure and recursively from every type reached through its fields.

The fingerprint is independent of the encoding identity. Changing from `rkyv` to `serde_json`, or to any future encoding, changes the encoding portion of the storage identity but not the schema fingerprint.

A fingerprint describes schema, not Rust memory layout. It must not depend on field offsets, padding, enum layout, compiler version, target architecture, or any other toolchain-specific detail.

This makes the identity deterministic across toolchains: the same declared schema under the same encoding must produce the same storage identity wherever the library is built.


### Drift 

The fingerprinting scheme is part of the persistent format: once fingerprints are stored, the hash input, traversal order, truncation rule, normalization rules, and hash function cannot change silently.

This remains true whether the algorithm is owned by RedbDber or supplied by a pinned dependency. The stored fingerprint commits the project to the algorithm that produced it.

The fingerprint must change whenever an enum variant is added, removed, reordered, or structurally changed, including when that change occurs in any nested type reached through fields.

A fingerprint detects identity drift, but not its cause; validation can identify which table component diverged, while source history explains why.


## Outstanding questions

### Design decisions to make

### Research questions to resolve

- **Identifier limits.** Establish whether the engine bounds type-name length and what long identifiers cost. With this we can set a limit for length.

- **The fingerprint implementation.** Choose how to derive a deterministic structural fingerprint from the declared persistent schema. `type_hash` is closest to this model, but it is dormant and would need to be vendored because its algorithm becomes part of RedbDber’s persistent format once fingerprints are stored. `facet` can provide a maintained recursive shape graph, but adds another derive and still leaves RedbDber owning the hash walk, normalization rules, and truncation policy. The in-house route uses the existing attribute, which already enumerates stored fields and payload types, to emit a constant fingerprint that folds each local shape with each field type’s fingerprint through the trait system. Whichever route wins needs golden-fingerprint tests, a fixed policy for foreign types, and an explicit cycle rule for recursive structures.
