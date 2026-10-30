// Scratch: closure of named types that hold a Node, and the fn signatures and impl headers that mention one.
use std::{fs,path::{Path,PathBuf},collections::{HashMap,HashSet}};
use syn::visit::{self,Visit};use quote::ToTokens;
#[derive(Default)]struct S{types:HashMap<String,HashSet<String>>,sigs:Vec<(String,HashSet<String>)>,impls:Vec<String>,}
fn words(t:&str)->HashSet<String>{t.split(|c:char|!(c.is_alphanumeric()||c=='_')).filter(|w|!w.is_empty()).map(String::from).collect()}
impl<'a> Visit<'a> for S{
 fn visit_item_struct(&mut self,i:&'a syn::ItemStruct){self.types.entry(i.ident.to_string()).or_default().extend(words(&i.fields.to_token_stream().to_string()));}
 fn visit_item_enum(&mut self,i:&'a syn::ItemEnum){let mut w=HashSet::new();for v in &i.variants{w.extend(words(&v.fields.to_token_stream().to_string()))}self.types.entry(i.ident.to_string()).or_default().extend(w);}
 fn visit_item_type(&mut self,i:&'a syn::ItemType){self.types.entry(i.ident.to_string()).or_default().extend(words(&i.ty.to_token_stream().to_string()));}
 fn visit_signature(&mut self,s:&'a syn::Signature){self.sigs.push((s.ident.to_string(),words(&s.to_token_stream().to_string())));visit::visit_signature(self,s)}
 fn visit_item_impl(&mut self,i:&'a syn::ItemImpl){self.impls.push(i.self_ty.to_token_stream().to_string());visit::visit_item_impl(self,i)}
}
fn walk(p:&Path,v:&mut Vec<PathBuf>){for e in fs::read_dir(p).unwrap(){let e=e.unwrap().path();if e.is_dir(){walk(&e,v)}else if e.extension().map_or(false,|x|x=="rs"){v.push(e)}}}
fn main(){let root=std::env::args().nth(1).unwrap();let mut v=vec![];walk(Path::new(&root),&mut v);let mut s=S::default();
 for p in v{if let Ok(f)=syn::parse_file(&fs::read_to_string(&p).unwrap()){s.visit_file(&f)}}
 let mut hold:HashSet<String>=["Node","NodeList","NodeSlice","ModifierList"].iter().map(|x|x.to_string()).collect();
 loop{let n=hold.len();for (t,w) in &s.types{if !hold.contains(t)&&w.iter().any(|x|hold.contains(x)){hold.insert(t.clone());}}if hold.len()==n{break}}
 let sig=s.sigs.iter().filter(|(_,w)|w.iter().any(|x|hold.contains(x))).count();
 let imp=s.impls.iter().filter(|t|words(t).iter().any(|x|hold.contains(x))).count();
 println!("named types holding a node: {} of {}; fn signatures mentioning one: {} of {}; impl headers: {} of {}",hold.len(),s.types.len(),sig,s.sigs.len(),imp,s.impls.len());
 let mut h:Vec<_>=hold.iter().cloned().collect();h.sort();println!("{}",h.iter().take(60).cloned().collect::<Vec<_>>().join(" "));
}
