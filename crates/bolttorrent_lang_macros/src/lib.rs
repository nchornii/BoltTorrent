//! `Lf!("{n} of {total} files", "{n} из {total} файлов")`: `L` for a sentence with values in it.

use proc_macro::TokenStream;
use proc_macro2::{Ident, Span};
use quote::quote;
use syn::{
    Expr, LitStr, Token,
    parse::{Parse, ParseStream},
    parse_macro_input,
};

struct Input {
    en: LitStr,
    ru: LitStr,
    named: Vec<(Ident, Expr)>,
}

impl Parse for Input {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let en = input.parse()?;
        input.parse::<Token![,]>()?;
        let ru = input.parse()?;
        let mut named: Vec<(Ident, Expr)> = Vec::new();
        while !input.is_empty() {
            input.parse::<Token![,]>()?;
            if input.is_empty() {
                break;
            }
            let name: Ident = input.parse()?;
            input.parse::<Token![=]>()?;
            named.push((name, input.parse()?));
        }
        Ok(Input { en, ru, named })
    }
}

/// The values of a text as `format!` reads them: the name and how it is written (`{n:.1}`).
fn values(text: &LitStr) -> syn::Result<Vec<(String, String)>> {
    let said = text.value();
    let mut out: Vec<(String, String)> = Vec::new();
    let mut rest = said.as_str();
    while let Some(at) = rest.find('{') {
        rest = &rest[at + 1..];
        if let Some(then) = rest.strip_prefix('{') {
            rest = then;
            continue;
        }
        let end = rest.find('}').ok_or_else(|| syn::Error::new(text.span(), "a brace is not closed"))?;
        let (name, how) = rest[..end].split_once(':').unwrap_or((&rest[..end], ""));
        rest = &rest[end + 1..];
        if syn::parse_str::<Ident>(name).is_err() {
            return Err(syn::Error::new(
                text.span(),
                format!("give «{{{name}}}» a name (`{{total}}` and `total = …`): it is what a translator sees"),
            ));
        }
        if !out.iter().any(|(n, _)| n == name) {
            out.push((name.to_owned(), how.to_owned()));
        }
    }
    Ok(out)
}

/// A sentence in the window's language, as a `String`. Its values are named (`{total}`), taken from
/// the variables of that name or from `total = …` after the texts; English and Russian may use
/// different ones, and a translation may use any of them.
#[proc_macro]
#[allow(non_snake_case)]
pub fn Lf(input: TokenStream) -> TokenStream {
    let Input { en, ru, named } = parse_macro_input!(input as Input);
    let both = values(&en).and_then(|a| values(&ru).map(|b| (a, b)));
    let (en_has, ru_has) = match both {
        Ok(both) => both,
        Err(e) => return e.to_compile_error().into(),
    };
    for (name, _) in &named {
        if !en_has.iter().chain(&ru_has).any(|(n, _)| name == n) {
            return syn::Error::new(name.span(), "neither text has this value").to_compile_error().into();
        }
    }
    // Only what the text uses: `format!` refuses the rest.
    let given = |has: &[(String, String)]| {
        let own = named.iter().filter(|(name, _)| has.iter().any(|(n, _)| name == n));
        own.map(|(name, value)| quote!(#name = #value)).collect::<Vec<_>>()
    };
    let (en_given, ru_given) = (given(&en_has), given(&ru_has));
    let mut all = en_has.clone();
    all.extend(ru_has.iter().filter(|(n, _)| !en_has.iter().any(|(e, _)| e == n)).cloned());
    let each = all.iter().map(|(name, how)| {
        let text = LitStr::new(&format!("{{{}}}", if how.is_empty() { String::new() } else { format!(":{how}") }), Span::call_site());
        let value = named.iter().find(|(n, _)| n == name).map(|(_, v)| quote!(#v));
        let value = value.unwrap_or_else(|| {
            let ident = Ident::new(name, en.span());
            quote!(#ident)
        });
        quote!((#name, ::std::format!(#text, #value)))
    });
    // A name of its own, which a `{own}` of the text cannot mean.
    let tongue = Ident::new("tongue", Span::mixed_site());
    quote! {
        match ::bolttorrent_lang::lang() {
            ::bolttorrent_lang::Lang::En => ::std::format!(#en, #(#en_given),*),
            ::bolttorrent_lang::Lang::Ru => ::std::format!(#ru, #(#ru_given),*),
            ::bolttorrent_lang::Lang::Other(#tongue) => #tongue.fill(#en, #ru, &[#(#each),*]),
        }
    }
    .into()
}
