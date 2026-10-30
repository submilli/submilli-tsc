// Scratch call-graph scan: one JSON line per fn: file, self type, name, span, whether it has self, called names.
use std::fs; use std::path::{Path,PathBuf};
use syn::visit::{self,Visit}; use syn::spanned::Spanned; use quote::ToTokens;
use serde_json::json;
struct V{file:String,imp:Vec<String>,stack:Vec<Fun>,out:Vec<serde_json::Value>,test:usize}
struct Fun{name:String,start:usize,end:usize,has_self:bool,calls:Vec<(String,String,usize)>,params:String,ret:String,imp:String,is_trait:bool,test:bool}
fn cfg_test(a:&[syn::Attribute])->bool{a.iter().any(|x|{let s=x.to_token_stream().to_string();s.contains("cfg")&&s.contains("test")&&!s.contains("not")|| s.contains("# [test]")})}
impl V{
 fn enter(&mut self,sig:&syn::Signature,sp:proc_macro2::Span,attrs:&[syn::Attribute],is_trait:bool){
  let mut ps=String::new();for i in sig.inputs.iter(){ps.push_str(&i.to_token_stream().to_string());ps.push(',')}
  let ret=match &sig.output{syn::ReturnType::Default=>String::new(),syn::ReturnType::Type(_,t)=>t.to_token_stream().to_string()};
  let has_self=sig.receiver().is_some();
  self.stack.push(Fun{name:sig.ident.to_string(),start:sp.start().line,end:sp.end().line,has_self,calls:vec![],params:ps,ret,imp:self.imp.last().cloned().unwrap_or_default(),is_trait,test:self.test>0||cfg_test(attrs)});
 }
 fn leave(&mut self){let f=self.stack.pop().unwrap();self.out.push(json!({"file":self.file,"imp":f.imp,"name":f.name,"start":f.start,"end":f.end,"self":f.has_self,"params":f.params,"ret":f.ret,"trait":f.is_trait,"test":f.test,"calls":f.calls}));}
}
impl<'a> Visit<'a> for V{
 fn visit_item_mod(&mut self,i:&'a syn::ItemMod){let t=cfg_test(&i.attrs);if t{self.test+=1}visit::visit_item_mod(self,i);if t{self.test-=1}}
 fn visit_item_impl(&mut self,i:&'a syn::ItemImpl){
  let ty=i.self_ty.to_token_stream().to_string();let tr=i.trait_.as_ref().map(|t|t.1.to_token_stream().to_string()).unwrap_or_default();
  self.imp.push(if tr.is_empty(){ty}else{format!("{tr} for {ty}")});visit::visit_item_impl(self,i);self.imp.pop();}
 fn visit_item_fn(&mut self,i:&'a syn::ItemFn){self.enter(&i.sig,i.span(),&i.attrs,false);visit::visit_item_fn(self,i);self.leave()}
 fn visit_impl_item_fn(&mut self,i:&'a syn::ImplItemFn){self.enter(&i.sig,i.span(),&i.attrs,false);visit::visit_impl_item_fn(self,i);self.leave()}
 fn visit_trait_item_fn(&mut self,i:&'a syn::TraitItemFn){self.enter(&i.sig,i.span(),&i.attrs,true);visit::visit_trait_item_fn(self,i);self.leave()}
 fn visit_expr_method_call(&mut self,e:&'a syn::ExprMethodCall){if let Some(f)=self.stack.last_mut(){f.calls.push(("m".into(),e.method.to_string(),e.method.span().start().line))}visit::visit_expr_method_call(self,e)}
 fn visit_expr_call(&mut self,e:&'a syn::ExprCall){if let syn::Expr::Path(p)=&*e.func{if let (Some(f),Some(s))=(self.stack.last_mut(),p.path.segments.last()){let q=p.path.segments.iter().map(|s|s.ident.to_string()).collect::<Vec<_>>().join("::");f.calls.push(("p".into(),q,s.ident.span().start().line))}}visit::visit_expr_call(self,e)}
 fn visit_macro(&mut self,m:&'a syn::Macro){ // scan tokens of macro args for idents followed by ( : approximate
  let ts:Vec<_>=m.tokens.clone().into_iter().collect();fn walk(ts:&[proc_macro2::TokenTree],f:&mut Fun){for w in 0..ts.len(){if let proc_macro2::TokenTree::Group(g)=&ts[w]{let v:Vec<_>=g.stream().into_iter().collect();walk(&v,f)}
    if w+1<ts.len(){if let (proc_macro2::TokenTree::Ident(i),proc_macro2::TokenTree::Group(g))=(&ts[w],&ts[w+1]){if g.delimiter()==proc_macro2::Delimiter::Parenthesis{let is_m=w>0&&matches!(&ts[w-1],proc_macro2::TokenTree::Punct(p) if p.as_char()=='.');f.calls.push((if is_m{"m"}else{"p"}.into(),i.to_string(),i.span().start().line))}}}}}
  if let Some(f)=self.stack.last_mut(){walk(&ts,f)}visit::visit_macro(self,m)}
}
fn walk(p:&Path,v:&mut Vec<PathBuf>){for e in fs::read_dir(p).unwrap(){let e=e.unwrap().path();if e.is_dir(){walk(&e,v)}else if e.extension().map_or(false,|x|x=="rs"){v.push(e)}}}
fn main(){let root=std::env::args().nth(1).unwrap();let mut fsv=vec![];walk(Path::new(&root),&mut fsv);fsv.sort();
 for p in fsv{let t=fs::read_to_string(&p).unwrap();let Ok(ast)=syn::parse_file(&t) else{eprintln!("skip {:?}",p);continue};
  let rel=p.strip_prefix(&root).unwrap().to_string_lossy().to_string();let mut v=V{file:rel,imp:vec![],stack:vec![],out:vec![],test:0};v.visit_file(&ast);for o in v.out{println!("{}",o)}}}
