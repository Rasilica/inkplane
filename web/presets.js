// Name, paper, ink, accent, surface, corner radius, shadow, finish.
const uiPresets=[
 ["Studio Minimal","ffffff","18181b","27272a","f4f4f5",6,2],
 ["Swiss Grid","ffffff","171717","cf2712","ededeb",0,0,"grid"],
 ["Quiet SaaS","ffffff","14254a","2458ca","edf3ff",10,4],
 ["Soft Neutral","fffdf7","39352f","825634","f1eae0",18,6],
 ["Editorial","fffcf6","241c19","883331","f5eada",0,0,"serif"],
 ["Mono","202020","f8f8f8","eeeeee","363636",3,0,"mono"],
 ["Liquid Glass","f3faff","10264c","1258b4","c9e5ff",24,8,"liquid"],
 ["Frosted Glass","fbfdff","192743","304fa4","dce9fb",18,6,"frost"],
 ["Aurora","1d1642","faf9ff","b9f7da","382f65",20,10,"554171"],
 ["Mesh Gradient","fffaff","441f55","8130a2","f0dcff",22,4,"d5f2ff"],
 ["Holographic","fefeff","243658","5441be","d8fafa",12,5,"ecd7ff"],
 ["Iridescent","fffaf7","362646","8b3373","f2dfee",24,6,"ccefe5"],
 ["Soft Chrome","f4f6fa","152234","374961","c7d1dc",12,7,"aabaca"],
 ["Grain Gradient","fff8eb","40231a","9d381f","ffdfba",14,6,"f1c6ac"],
 ["Acrylic","f9fcff","182c45","07589c","d4e5f0",8,8,"panel"],
 ["Clay","fffaf7","402947","823998","f8e4ef",26,12,"clay"],
 ["Bento Grid","ffffff","161b2a","4730b5","edeaff",24,3,"grid"],
 ["Neo Brutalism","fffaea","171717","ffda40","f6e6a7",2,6,"bold"],
 ["Y2K","fdf5ff","491052","a90070","ffd4fc",30,5,"bceeff"],
 ["Dark Premium","16171d","fff9ea","e7c380","292831",12,8,"serif"],
 ["Pastel","fffaff","38324e","6240af","ece1ff",20,3],
 ["Nordic","fafbf5","203328","32664c","dee8da",6,3],
 ["Cyber","081827","eeffff","47ffd4","15384a",3,8,"mono"],
 ["Retro Pixel","222148","fffae7","ffbc65","413a69",0,0,"pixel"],
 ["Korean Commerce","ffffff","191d24","db243a","fff0f1",8,2],
 ["Luxury","fffcf4","292018","704a24","f1e5ce",2,3,"serif"]
]
for(const [name] of uiPresets)$("assetTheme").add(new Option(name))

function presetTools([name,paper,foreground,primary,surface,radius,s,finish]){
 const [bg,ink,accent,soft]=[paper,foreground,primary,surface].map(hex=>"#"+hex)
 const dark=parseInt(paper.slice(0,2),16)<128
 const muted=dark?"#c3cad9":"#525669"
 const line=dark?"#50536a":"#d0d4df"
 const onAccent=dark||primary==="ffda40"?"#151624":"#ffffff"
 const c={bg,ink,accent,soft,line,onAccent,muted,success:dark?"#7deac3":"#067453",danger:dark?"#ff97ab":"#b52340"}
 function decorate(l){
  if(l.kind==="text"){
   const font=["mono","pixel"].includes(finish)?"monospace":finish==="serif"&&l.bold?"serif":"system-ui"
   return {...l,style:{...l.style,font}}
  }
  if(l.kind!=="rect"||l.w<60||l.h<28)return l
  const style={...l.style,radius:Math.min(radius,Math.floor(l.h/2))}
  if(l.color===bg&&l.h>=60){
   style.shadow=s
   if(["liquid","frost","panel"].includes(finish))style.glass={...glassPresets[finish],tint:64}
   if(finish&&/^[a-f0-9]{6}$/.test(finish)){
    const end="#"+finish
    if(name==="Mesh Gradient"||name==="Aurora")
     style.gradient={kind:"radial",x:22,y:12,size:155,end,stops:[{at:54,color:soft}]}
    else if(name==="Soft Chrome"||name==="Holographic"||name==="Iridescent")
     style.gradient={kind:"linear",angle:120,end,stops:[{at:36,color:soft},{at:56,color:bg}]}
    else style.gradient=end
   }
   if(finish==="clay")style.innerShadow={...innerDefault,blur:12,y:-5,opacity:20}
  }
  if(["grid","bold","pixel"].includes(finish)&&[bg,accent].includes(l.color))
   style.border={...borderDefault,color:ink,width:finish==="grid"?1:2,opacity:finish==="grid"?20:95}
  return {...l,style}
 }
 return {c,s,decorate}
}
