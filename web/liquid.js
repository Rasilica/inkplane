// Preview only. Exports and the eyedropper always use the Rust filter.
let lensGPU
$('glassGPU').onchange=()=>paint()
function createLens(){
 const surface=document.createElement('canvas')
 const gl=surface.getContext('webgl2',{antialias:false,premultipliedAlpha:true})
 if(!gl)return null
 const program=linkProgram(gl,`
 void main(){
  vec2 p=vec2((gl_VertexID<<1)&2,gl_VertexID&2);
  gl_Position=vec4(p*2.-1.,0.,1.);
 }`,`
 precision highp float;
 uniform sampler2D backdrop;
 uniform vec2 size,light;
 uniform float radius,bend,rim,shift,strength,spread,saturation;
 uniform bool ellipse;
 out vec4 pixel;
 // Saturate each texel before interpolation, matching the Rust filter at high-contrast edges.
 vec4 texel(ivec2 p){
  vec4 c=texelFetch(backdrop,clamp(p,ivec2(0),ivec2(size)-1),0);
  float gray=floor(dot(c.rgb,vec3(.2126,.7152,.0722))*255.+.5)/255.;
  c.rgb=floor(clamp(mix(vec3(gray),c.rgb,saturation),vec3(0.),vec3(c.a))*255.+.5)/255.;
  return c;
 }
 vec4 sampleAt(vec2 p){
  vec2 pos=floor((p-.5)*256.)/256.;
  if(saturation==1.)return texture(backdrop,(pos+.5)/size);
  ivec2 i=ivec2(floor(pos));
  vec2 f=fract(pos);
  vec4 a=mix(texel(i),texel(i+ivec2(1,0)),f.x);
  vec4 b=mix(texel(i+ivec2(0,1)),texel(i+ivec2(1,1)),f.x);
  return mix(a,b,f.y);
 }
 void main(){
  vec2 at=vec2(gl_FragCoord.x,size.y-gl_FragCoord.y);
  vec2 halfSize=size*.5,p=at-halfSize,n;
  float depth;
  if(ellipse){
   float k=length(p/halfSize);
   vec2 gradient=p/(halfSize*halfSize);
   float distanceScale=max(length(gradient),1e-8);
   n=gradient/distanceScale;
   depth=k*(1.-k)/distanceScale;
  }else{
   vec2 q=abs(p)-halfSize+radius;
   vec2 side=vec2(q.x>q.y?1.:0.,q.x>q.y?0.:1.);
   bool corner=min(q.x,q.y)>0.;
   n=(corner?normalize(q):side)*mix(vec2(-1.),vec2(1.),step(vec2(0.),p));
   depth=radius-(corner?length(q):max(q.x,q.y));
  }
  if(depth<=0.||depth>=bend){pixel=texel(ivec2(at));return;}
  float edge=1.-depth/bend;
  vec2 offset=n*(shift*edge*edge);
  pixel=sampleAt(at-offset);
  if(spread>0.&&shift>0.&&pixel.a>0.){
   vec4 red=sampleAt(at-offset*(1.-.24*spread));
   vec4 green=sampleAt(at-offset*(1.-.12*spread));
   vec2 a=vec2(red.a,green.a);
   pixel.rg=mix(pixel.rg,vec2(red.r,green.g)*pixel.a/max(a,vec2(.00001)),min(a/pixel.a,vec2(1.)));
  }
  float lit=dot(n,light),shine=max(0.,1.-depth/rim);
  float alpha=floor(255.*strength*max(lit,-.35*lit)*shine*shine)/255.;
  pixel=mix(pixel,vec4(1.),alpha);
 }`)
 if(!program)return null
 const tex=gl.createTexture()
 gl.bindTexture(gl.TEXTURE_2D,tex)
 for(const key of [gl.TEXTURE_WRAP_S,gl.TEXTURE_WRAP_T])gl.texParameteri(gl.TEXTURE_2D,key,gl.CLAMP_TO_EDGE)
 gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_MIN_FILTER,gl.LINEAR)
 gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL,true)
 const uniform=name=>gl.getUniformLocation(program,name)
 const loc=Object.fromEntries(['size','light','radius','bend','rim','shift','strength','spread','saturation','ellipse'].map(k=>[k,uniform(k)]))
 return {surface,gl,draw(input,g,radius,ellipse){
  if(gl.isContextLost())return false
  const {width:w,height:h}=input
  if(surface.width!==w)surface.width=w
  if(surface.height!==h)surface.height=h
  gl.viewport(0,0,w,h)
  gl.texImage2D(gl.TEXTURE_2D,0,gl.RGBA,gl.RGBA,gl.UNSIGNED_BYTE,input)
  const limit=Math.min(w,h)/4,bend=Math.min(limit,g.refraction?24:6)
  const angle=(g.lightAngle??225)*Math.PI/180
  gl.uniform2f(loc.size,w,h)
  gl.uniform2f(loc.light,Math.cos(angle),Math.sin(angle))
  gl.uniform1i(loc.ellipse,Number(ellipse))
  gl.uniform1f(loc.radius,radius)
  gl.uniform1f(loc.bend,bend)
  gl.uniform1f(loc.rim,Math.min(limit,6))
  gl.uniform1f(loc.shift,g.refraction*bend/200)
  gl.uniform1f(loc.strength,g.highlight*.008)
  gl.uniform1f(loc.spread,(g.dispersion??0)/100)
  gl.uniform1f(loc.saturation,(g.saturation??100)/100)
  gl.drawArrays(gl.TRIANGLES,0,3)
  return gl.getError()===gl.NO_ERROR&&!gl.isContextLost()
 }}
}
function previewGlass(t,g,radius,ellipse){
 if(lensGPU===undefined)lensGPU=createLens()
 if(!lensGPU?.draw(t.canvas,g,radius,ellipse)){
  $('glassGPU').checked=false
  $('glassGPU').disabled=true
  return false
 }
 t.save()
 t.resetTransform()
 t.globalCompositeOperation='copy'
 t.drawImage(lensGPU.surface,0,0)
 t.restore()
 return true
}
