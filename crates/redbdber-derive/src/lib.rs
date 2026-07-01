//! RedbDber - Derive
//! =================
//!
//! Attribute macros for RedbDber storage traits.

extern crate proc_macro;

mod expand;
mod fields;
mod model;
mod validate;

#[proc_macro_attribute]
pub fn redbdber(
    attr: proc_macro::TokenStream,
    item: proc_macro::TokenStream,
) -> proc_macro::TokenStream {
    let plan = match crate::model::Plan::parse(attr.into()) {
        Ok(plan) => plan,
        Err(error) => return error.into_compile_error().into(),
    };

    let derive_input = match syn::parse::<syn::DeriveInput>(item) {
        Ok(derive_input) => derive_input,
        Err(error) => return error.into_compile_error().into(),
    };

    let out = crate::validate::validate(&derive_input, &plan)
        .and_then(|()| crate::expand::expand(&crate::model::Input::from(derive_input), &plan));

    match out {
        Ok(tokens) => tokens.into(),
        Err(error) => error.into_compile_error().into(),
    }
}

#[cfg(test)]
mod tests {
    use quote::quote;

    fn expand(attr: proc_macro2::TokenStream, item: syn::DeriveInput) -> syn::Result<String> {
        let plan = crate::model::Plan::parse(attr)?;
        crate::validate::validate(&item, &plan)?;
        crate::expand::expand(&crate::model::Input::from(item), &plan)
            .map(|tokens| tokens.to_string())
    }

    #[test]
    fn encoded_key_and_value_dedup_to_one_rkyv_admission() {
        let tokens = expand(
            quote!(key(encoded), value(encoded)),
            syn::parse_quote! {
                struct Thing(u64);
            },
        )
        .unwrap();

        assert_eq!(tokens.matches("unsafe impl").count(), 1, "{tokens}");
        assert_eq!(tokens.matches("RkyvKey").count(), 1, "{tokens}");
        assert!(tokens.contains("Archive"), "{tokens}");
    }

    #[test]
    fn native_newtype_does_not_emit_rkyv_support() {
        let tokens = expand(
            quote!(key(native)),
            syn::parse_quote! {
                struct JobId(u64);
            },
        )
        .unwrap();

        assert!(tokens.contains("NativeNewtype"), "{tokens}");
        assert!(!tokens.contains("RkyvAdmitted"), "{tokens}");
        assert!(!tokens.contains("Archive"), "{tokens}");
    }

    #[test]
    fn bare_attribute_reports_discovery_error() {
        let error = match crate::model::Plan::parse(proc_macro2::TokenStream::new()) {
            Ok(_) => panic!("bare attribute should fail"),
            Err(error) => error,
        };
        let message = error.to_string();

        assert!(message.contains("needs at least one storage spec"));
        assert!(message.contains("key(native)"));
        assert!(message.contains("value(encoded)"));
    }

    #[cfg(not(feature = "serde-json"))]
    #[test]
    fn serde_json_reports_feature_error_when_disabled() {
        let error = match crate::model::Plan::parse(quote!(value(encoded(serde_json)))) {
            Ok(_) => panic!("serde_json should require its feature"),
            Err(error) => error,
        };

        assert!(
            error
                .to_string()
                .contains("requires the `redbdber/serde-json` feature")
        );
    }

    #[test]
    fn encoded_format_rejects_extra_tokens() {
        let error = match crate::model::Plan::parse(quote!(value(encoded(rkyv extra)))) {
            Ok(_) => panic!("encoded format should reject extra tokens"),
            Err(error) => error,
        };

        assert!(
            error
                .to_string()
                .contains("encoded format takes exactly one identifier")
        );

        let error = match crate::model::Plan::parse(quote!(value(encoded(rkyv) extra))) {
            Ok(_) => panic!("encoded category should reject trailing tokens"),
            Err(error) => error,
        };

        assert!(
            error
                .to_string()
                .contains("unexpected tokens after encoded format")
        );
    }

    #[cfg(feature = "serde-json")]
    #[test]
    fn serde_json_expansion_derives_serde() {
        let tokens = expand(
            quote!(value(encoded(serde_json))),
            syn::parse_quote! {
                struct Payload {
                    value: String,
                }
            },
        )
        .unwrap();

        assert!(tokens.contains("Serialize"), "{tokens}");
        assert!(tokens.contains("Deserialize"), "{tokens}");
        assert!(!tokens.contains("RkyvAdmitted"), "{tokens}");
    }
}
