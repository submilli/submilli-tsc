// ARC-010 scanner: one JSON line per fn with exact positions.
use std::fs; use std::path::{Path,PathBuf};
use syn::visit::{self,Visit}; use syn::spanned::Spanned; use quote::ToTokens;
use serde_json::json;
struct V{file:String,imp:Vec<(String,String)>,out:Vec<serde_json::Value>,test:usize}
fn cfg_test(a:&[syn::Attribute])->bool{a.iter().any(|x|{let s=x.to_token_stream().to_string();s.contains("cfg")&&s.contains("test")&&!s.contains("not")})}
fn is_test_attr(a:&[syn::Attribute])->bool{a.iter().any(|x|x.path().is_ident("test"))}
impl V{
 fn rec(&mut self,sig:&syn::Signature,sp:proc_macro2::Span,attrs:&[syn::Attribute],decl:bool,body:Option<&syn::Block>){
  let mut ps=String::new();for i in sig.inputs.iter(){ps.push_str(&i.to_token_stream().to_string());ps.push(',')}
  let open=sig.paren_token.span.open().start();
  let close=sig.paren_token.span.close().start();
  let recv=sig.receiver().map(|r|{let e=r.span().end();(e.line,e.column)});
  let (imp,tr)=self.imp.last().cloned().unwrap_or_default();
  let (bl,bc)=body.map(|b|{let s=b.brace_token.span.open().start();(s.line,s.column)}).unwrap_or((0,0));
  self.out.push(json!({"file":self.file,"imp":imp,"tr":tr,"name":sig.ident.to_string(),"start":sp.start().line,"end":sp.end().line,
   "self":sig.receiver().is_some(),"n":sig.inputs.len(),"params":ps,"decl":decl,"test":self.test>0||cfg_test(attrs),"testfn":is_test_attr(attrs),
   "open":[open.line,open.column],"close":[close.line,close.column],"recv":recv,"body":[bl,bc]}));
 }
}
impl<'a> Visit<'a> for V{
 fn visit_item_mod(&mut self,i:&'a syn::ItemMod){let t=cfg_test(&i.attrs);if t{self.test+=1}visit::visit_item_mod(self,i);if t{self.test-=1}}
 fn visit_item_impl(&mut self,i:&'a syn::ItemImpl){
  let ty=i.self_ty.to_token_stream().to_string();
  let tr=i.trait_.as_ref().map(|t|t.1.segments.last().map(|s|s.ident.to_string()).unwrap_or_default()).unwrap_or_default();
  self.imp.push((ty,tr));visit::visit_item_impl(self,i);self.imp.pop();}
 fn visit_item_trait(&mut self,i:&'a syn::ItemTrait){
  self.imp.push((String::new(),i.ident.to_string()));visit::visit_item_trait(self,i);self.imp.pop();}
 fn visit_item_fn(&mut self,i:&'a syn::ItemFn){self.rec(&i.sig,i.span(),&i.attrs,false,Some(&i.block));
  let saved=std::mem::take(&mut self.imp);visit::visit_item_fn(self,i);self.imp=saved;}
 fn visit_impl_item_fn(&mut self,i:&'a syn::ImplItemFn){self.rec(&i.sig,i.span(),&i.attrs,false,Some(&i.block));
  let saved=std::mem::take(&mut self.imp);visit::visit_impl_item_fn(self,i);self.imp=saved;}
 fn visit_trait_item_fn(&mut self,i:&'a syn::TraitItemFn){self.rec(&i.sig,i.span(),&i.attrs,true,i.default.as_ref());
  let saved=std::mem::take(&mut self.imp);visit::visit_trait_item_fn(self,i);self.imp=saved;}
}
fn walk(p:&Path,v:&mut Vec<PathBuf>){for e in fs::read_dir(p).unwrap(){let e=e.unwrap().path();if e.is_dir(){walk(&e,v)}else if e.extension().map_or(false,|x|x=="rs"){v.push(e)}}}
fn main(){let root=std::env::args().nth(1).unwrap();let mut fsv=vec![];walk(Path::new(&root),&mut fsv);fsv.sort();
 for p in fsv{let t=fs::read_to_string(&p).unwrap();let Ok(ast)=syn::parse_file(&t) else{eprintln!("skip {:?}",p);continue};
  let rel=p.strip_prefix(&root).unwrap().to_string_lossy().to_string();let mut v=V{file:rel,imp:vec![],out:vec![],test:0};v.visit_file(&ast);for o in v.out{println!("{}",o)}}}
