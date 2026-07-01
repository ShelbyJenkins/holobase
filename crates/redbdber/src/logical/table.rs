// todo
// table:
//   API:
//    - LogicalTypeName +
//    - Version
//    - codified as part of the name
//    - Migration functions???
//    - Key/value types
//    - encoding types for key/value types???

// Keys and values can be used in multiple tables.
// Keys and values can use different encoding types in different tables.
// Tables are versioned and must be migratable between versions.
// So how do we handling versioning? If we implement it for each key and value, it will be annoying to create a new table using a non-zero version.
// but if we only implement it for tables, then we will have to implement it for each table which will be annoying if we update a key or value used by multiple tables and need to update all consumer tables.
