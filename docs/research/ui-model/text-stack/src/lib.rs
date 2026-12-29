#[cfg(feature="text")]
#[no_mangle]
pub extern "C" fn layout(p:*const u8,n:usize,font:*const u8,fl:usize)->f32{
    use parley::*;
    let text=unsafe{std::str::from_utf8_unchecked(std::slice::from_raw_parts(p,n))};
    let data=unsafe{std::slice::from_raw_parts(font,fl)}.to_vec();
    let mut f=FontContext::new(); let mut l:LayoutContext<()>=LayoutContext::new();
    f.collection.register_fonts(data.into(),None);
    let mut b=l.ranged_builder(&mut f,text,1.0,true);
    b.push_default(StyleProperty::FontSize(16.0));
    let mut lay:Layout<()>=b.build(text); lay.break_all_lines(Some(200.0));
    lay.height()
}
#[cfg(not(feature="text"))]
#[no_mangle]
pub extern "C" fn add(a:i32,b:i32)->i32{a+b}

#[cfg(feature="draw")]
#[no_mangle]
pub extern "C" fn draw(p:*const u8,n:usize,font:*const u8,fl:usize,rows:usize,w:u16,h:u16)->usize{
    use parley::*; use vello_cpu::{Pixmap,RenderContext,Resources,Glyph,kurbo::Rect,color::palette::css};
    let text=unsafe{std::str::from_utf8_unchecked(std::slice::from_raw_parts(p,n))};
    let data=unsafe{std::slice::from_raw_parts(font,fl)}.to_vec();
    let mut f=FontContext::new(); let mut l:LayoutContext<()>=LayoutContext::new();
    let fam=f.collection.register_fonts(data.into(),None);
    let name=f.collection.family_name(fam[0].0).unwrap().to_string();
    let mut ctx=RenderContext::new(w,h); let mut res=Resources::new();
    ctx.set_paint(css::WHITE); ctx.fill_rect(&Rect::new(0.,0.,w as f64,h as f64));
    let mut count=0;
    for r in 0..rows {
        let mut b=l.ranged_builder(&mut f,text,1.0,true); b.push_default(StyleProperty::FontSize(13.0));
        b.push_default(FontFamily::named(&name));
        let mut lay:Layout<()>=b.build(text); lay.break_all_lines(Some(w as f32));
        let y=((r*18)%(h as usize)) as f32;
        for line in lay.lines(){ for it in line.items(){ if let PositionedLayoutItem::GlyphRun(g)=it{
            let run=g.run(); let gl:Vec<Glyph>=g.positioned_glyphs().map(|q|Glyph{id:q.id as u32,x:q.x,y:q.y+y}).collect(); count+=gl.len();
            ctx.set_paint(css::BLACK);
            let _=ctx.glyph_run(&mut res,run.font()).font_size(run.font_size()).fill_glyphs(gl.into_iter());
        }}}
    }
    let mut px=Pixmap::new(w,h); ctx.flush(); ctx.render(&mut px,&mut res);
    let dark=px.data().iter().filter(|c|c.r<128).count();
    if dark==0 {0} else {count}
}
#[no_mangle] pub extern "C" fn alloc(n:usize)->*mut u8{let mut v=Vec::<u8>::with_capacity(n);let p=v.as_mut_ptr();std::mem::forget(v);p}
