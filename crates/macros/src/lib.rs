//! Macros for writing Ferrous Native modules. Use them through the
//! `ferrous-native` crate, which has the documentation and examples.
#![forbid(unsafe_code)]

use proc_macro::TokenStream;
use proc_macro2::{Span, TokenStream as Tokens};
use quote::quote;
use syn::spanned::Spanned;
use syn::{
    Attribute, Data, DeriveInput, Error, Expr, Fields, FnArg, ImplItem, ItemImpl, Lit, Meta, Pat,
    Result, ReturnType, Type, Visibility, parse_macro_input,
};

/// Makes the `pub` methods of an `impl` block callable from JavaScript.
#[proc_macro_attribute]
pub fn native_module(args: TokenStream, item: TokenStream) -> TokenStream {
    if !args.is_empty() {
        return Error::new(Span::call_site(), "native_module takes no arguments")
            .into_compile_error()
            .into();
    }
    let item = parse_macro_input!(item as ItemImpl);
    expand_module(item).unwrap_or_else(Error::into_compile_error).into()
}

/// Lets a struct with named fields be used in module methods. JavaScript sees
/// an object with the same fields in camel case.
#[proc_macro_derive(JsObject)]
pub fn js_object(item: TokenStream) -> TokenStream {
    let item = parse_macro_input!(item as DeriveInput);
    expand_object(&item).unwrap_or_else(Error::into_compile_error).into()
}

fn expand_module(mut item: ItemImpl) -> Result<Tokens> {
    if let Some((_, path, _)) = &item.trait_ {
        return Err(Error::new(path.span(), "native_module does not work on trait impls"));
    }
    if !item.generics.params.is_empty() {
        return Err(Error::new(item.generics.span(), "a native module cannot be generic"));
    }
    let ty = item.self_ty.clone();
    let name = match &*ty {
        Type::Path(path) => {
            path.path.segments.last().expect("a path has segments").ident.to_string()
        }
        other => return Err(Error::new(other.span(), "expected a named type")),
    };
    let docs = docs(&item.attrs);
    let mut specs = Vec::new();
    let mut arms = Vec::new();

    for member in &mut item.items {
        let ImplItem::Fn(method) = member else { continue };
        let background = take_attribute(&mut method.attrs, "background")?;
        if !matches!(method.vis, Visibility::Public(_)) {
            if let Some(span) = background {
                return Err(Error::new(span, "only `pub` methods can be called from JavaScript"));
            }
            continue;
        }
        let sig = &method.sig;
        if let Some(asyncness) = sig.asyncness {
            return Err(Error::new(
                asyncness.span(),
                "async methods are not supported. Use `#[background]` to run on another thread",
            ));
        }
        if !sig.generics.params.is_empty() {
            return Err(Error::new(
                sig.generics.span(),
                "methods called from JavaScript cannot be generic",
            ));
        }
        let mut inputs = sig.inputs.iter();
        match inputs.next() {
            Some(FnArg::Receiver(r)) if r.reference.is_some() && r.mutability.is_none() => {}
            // An associated function such as `new` is not part of the module.
            Some(FnArg::Typed(_)) | None if background.is_none() => continue,
            _ => {
                return Err(Error::new(
                    sig.span(),
                    "methods called from JavaScript take `&self`. Use a `Mutex` or an atomic for state",
                ));
            }
        }

        let ident = &sig.ident;
        let js_name = camel_case(&ident.to_string());
        let method_docs = self::docs(&method.attrs);
        let returns = match &sig.output {
            ReturnType::Default => quote!(()),
            ReturnType::Type(_, ty) => quote!(#ty),
        };
        let mut arg_specs = Vec::new();
        let mut arg_reads = Vec::new();
        for (index, input) in inputs.enumerate() {
            let FnArg::Typed(input) = input else { unreachable!("only the first can be self") };
            let Pat::Ident(pattern) = &*input.pat else {
                return Err(Error::new(input.pat.span(), "arguments need a plain name"));
            };
            let arg_name = camel_case(&pattern.ident.to_string());
            let arg_ty = &input.ty;
            arg_specs.push(quote! {
                (#arg_name, <#arg_ty as ::ferrous_native::module::TsType>::ts_type())
            });
            arg_reads.push(quote! {
                ::ferrous_native::module::argument::<#arg_ty>(args, #index, #arg_name)?
            });
        }
        let is_background = background.is_some();
        specs.push(quote! {
            ::ferrous_native::module::MethodSpec {
                name: #js_name,
                docs: #method_docs,
                args: ::std::vec![#(#arg_specs),*],
                returns: <#returns as ::ferrous_native::module::MethodReturn>::ts_return(),
                background: #is_background,
            }
        });
        arms.push(quote! {
            #js_name => ::ferrous_native::module::MethodReturn::into_call_result(
                Self::#ident(self, #(#arg_reads),*)
            ),
        });
    }
    if specs.is_empty() {
        return Err(Error::new(
            ty.span(),
            "a native module needs at least one `pub fn` with `&self`",
        ));
    }

    Ok(quote! {
        #item

        impl ::ferrous_native::module::Module for #ty {
            fn spec(&self) -> ::ferrous_native::module::ModuleSpec {
                ::ferrous_native::module::ModuleSpec {
                    name: #name,
                    docs: #docs,
                    methods: ::std::vec![#(#specs),*],
                }
            }

            fn call(
                &self,
                method: &str,
                args: &[::ferrous_native::Value],
            ) -> ::std::result::Result<::ferrous_native::Value, ::ferrous_native::module::ModuleError> {
                match method {
                    #(#arms)*
                    _ => ::std::result::Result::Err(
                        ::ferrous_native::module::ModuleError::UnknownMethod(method.into()),
                    ),
                }
            }
        }
    })
}

fn expand_object(item: &DeriveInput) -> Result<Tokens> {
    if !item.generics.params.is_empty() {
        return Err(Error::new(item.generics.span(), "JsObject does not support generics"));
    }
    let Data::Struct(data) = &item.data else {
        return Err(Error::new(item.ident.span(), "JsObject works only on structs"));
    };
    let Fields::Named(fields) = &data.fields else {
        return Err(Error::new(item.ident.span(), "JsObject needs named fields"));
    };
    let ident = &item.ident;
    let names: Vec<_> = fields.named.iter().map(|f| f.ident.as_ref().expect("named")).collect();
    let types: Vec<_> = fields.named.iter().map(|f| &f.ty).collect();
    let js_names: Vec<_> = names.iter().map(|name| camel_case(&name.to_string())).collect();
    Ok(quote! {
        impl ::ferrous_native::module::FromValue for #ident {
            fn from_value(
                value: &::ferrous_native::Value,
            ) -> ::std::result::Result<Self, ::std::string::String> {
                ::std::result::Result::Ok(Self {
                    #(#names: ::ferrous_native::module::property(value, #js_names)?,)*
                })
            }
        }

        impl ::ferrous_native::module::IntoValue for #ident {
            fn into_value(self) -> ::ferrous_native::Value {
                ::ferrous_native::Value::Object(::std::vec![
                    #((
                        ::std::string::String::from(#js_names),
                        ::ferrous_native::module::IntoValue::into_value(self.#names),
                    )),*
                ])
            }
        }

        impl ::ferrous_native::module::TsType for #ident {
            fn ts_type() -> ::std::string::String {
                let fields: ::std::vec::Vec<::std::string::String> = ::std::vec![
                    #(::std::format!(
                        "{}{}: {}",
                        #js_names,
                        if <#types as ::ferrous_native::module::TsType>::is_optional() { "?" } else { "" },
                        <#types as ::ferrous_native::module::TsType>::ts_type(),
                    )),*
                ];
                ::std::format!("{{ {} }}", fields.join("; "))
            }
        }
    })
}

/// Removes `#[name]` and returns where it was.
fn take_attribute(attrs: &mut Vec<Attribute>, name: &str) -> Result<Option<Span>> {
    let Some(index) = attrs.iter().position(|attr| attr.path().is_ident(name)) else {
        return Ok(None);
    };
    let attr = attrs.remove(index);
    attr.meta.require_path_only()?;
    Ok(Some(attr.span()))
}

/// Joins doc comment lines.
fn docs(attrs: &[Attribute]) -> String {
    let lines: Vec<String> = attrs
        .iter()
        .filter_map(|attr| match &attr.meta {
            Meta::NameValue(meta) if meta.path.is_ident("doc") => match &meta.value {
                Expr::Lit(lit) => match &lit.lit {
                    Lit::Str(text) => Some(text.value().trim().to_owned()),
                    _ => None,
                },
                _ => None,
            },
            _ => None,
        })
        .collect();
    lines.join("\n")
}

fn camel_case(name: &str) -> String {
    let mut words = name.trim_start_matches("r#").split('_').filter(|word| !word.is_empty());
    let mut out = words.next().unwrap_or_default().to_owned();
    for word in words {
        let mut chars = word.chars();
        out.extend(chars.next().map(|c| c.to_ascii_uppercase()));
        out.push_str(chars.as_str());
    }
    out
}
