// Run inside ego-browser nodejs with an absolute root, a trusted brief and an isolated page.
const fs = await import('node:fs/promises')
const {execFileSync} = await import('node:child_process')
const {pathToFileURL} = await import('node:url')
const dir = await fs.mkdtemp(root + '/target/visual-')
const design = (input,mode="design") => JSON.parse(execFileSync(root + '/target/release/inkplane-agent',
  [mode], {stdio:['pipe','pipe','pipe'],input:JSON.stringify(input), maxBuffer:32*1024*1024}))
const save = (name, value) => fs.writeFile(dir+'/'+name+'.json',JSON.stringify(value))
console.log(dir)

async function capture(html, index, name, frame) {
  const file = dir+'/'+name+'.html'
  await fs.writeFile(file, html)
  await page.cdp('Emulation.setDeviceMetricsOverride', {
    width:frame.width, height:frame.height, deviceScaleFactor:1, mobile:false
  })
  await page.goto(pathToFileURL(file).href)
  await page.evaluate(async i => {
    document.querySelectorAll('section').forEach((s,n) => { if (n!==i) s.remove() })
    // Keep the requested artboard width even on platforms with non-overlay scrollbars.
    document.documentElement.style.overflow='hidden'
    document.body.style.overflow='hidden'
    await Promise.all([...document.images].map(image=>image.decode()))
    await document.fonts.ready
    await new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve)))
  }, index)
  const path = dir+'/'+name+'.png'
  await page.screenshot({path})
  if(name.endsWith("-before"))return
  return page.evaluate(async png => {
    const img = new Image()
    img.src = 'data:image/png;base64,'+png
    await img.decode()
    if (img.width!==innerWidth || img.height!==innerHeight) throw Error('Unexpected capture scale')
    const canvas = document.createElement('canvas')
    canvas.width = img.width
    canvas.height = img.height
    const ctx = canvas.getContext('2d',{willReadFrequently:true})
    ctx.drawImage(img,0,0)
    const linear = Array.from({length:256},(_,i)=>{
      const c=i/255
      return c<=.04045 ? c/12.92 : ((c+.055)/1.055)**2.4
    })
    function contrast(node,style) {
      const r=node.getBoundingClientRect()
      const x=Math.ceil(r.left), y=Math.ceil(r.top)
      const w=Math.floor(r.right)-x, h=Math.floor(r.bottom)-y
      if (x<0 || y<0 || x+w>img.width || y+h>img.height || w<1 || h<1) return null
      if(r.height>parseFloat(style.lineHeight)*node.textContent.split('\n').length+1 || node.scrollWidth>node.clientWidth+1)return null
      const pixels=ctx.getImageData(x,y,w,h).data
      let low=1, high=0
      for(let i=0;i<pixels.length;i+=4){
        const l=.2126*linear[pixels[i]]+.7152*linear[pixels[i+1]]+.0722*linear[pixels[i+2]]
        low=Math.min(low,l)
        high=Math.max(high,l)
      }
      return (high+.05)/(low+.05)
    }
    return Object.fromEntries([...document.querySelectorAll('h1,h2,h3,p,button')].map(node=>{
      const style=getComputedStyle(node), text=node.textContent
      ctx.font=style.font
      const em=Math.max(...text.split('\n').map(line=>ctx.measureText(line).width))/parseFloat(style.fontSize)
      return [node.dataset.id,{text,em,contrast:contrast(node,style)}]
    }))
  }, (await fs.readFile(path)).toString('base64'))
}

// Keep brand copy in escaped text nodes. Accent values are validated #RRGGBB.
function gallery(result,pass){
  const {widths,brand,goal,tone}=result.intent
  const escape=text=>text.replaceAll('&','&amp;').replaceAll('<','&lt;').replaceAll('>','&gt;')
  const goals={convert:'행동 유도',story:'이야기 전달',compare:'정보 비교'}
  const tones={bold:'대담함',warm:'따뜻함',precise:'정밀함'}
  const labels={style:'요청한 스타일',goal:'디자인 목적',tone:'브랜드 분위기',warnings:'더 적은 경고',default:'기본 순서'}
  const directions={studio:'선명한 제목과 가운데 정렬한 버튼',editorial:'세리프 글꼴과 넓은 여백',compact:'좁은 간격과 촘촘한 정보 배치'}
  const brief=[brand&&escape(brand.name),goals[goal],tones[tone]].filter(Boolean).join(' · ')
  const pick=result.candidates[result.best]
  const reason=pick.warnings?'모든 시안에 확인할 항목이 있습니다.':`추천 기준 · ${labels[result.reason]}`
  const large=Math.max(...widths)
  const tabs=widths.map(w=>`<label><input type=radio name=size value="${w}" ${w===large?'checked':''}>${w}px</label>`).join('')
  const rules=widths.map(w=>`body:has(input[value="${w}"]:checked) figure[data-size="${w}"]{display:block}`).join('')
  const rows=result.candidates.map((c,i)=>{
    const {accentAdjusted,tokens}=c.views[0]
    const color=`<span class="chip" style="background:${tokens.accent}"></span>${accentAdjusted?brand.accent+' → ':''}${tokens.accent}`
    const frames=c.views.map(v=>{
      const source='pass-'+pass+'-'+c.name+'-'+v.width
      const labels={story:'이야기',action:'버튼',choices:'선택지'}
      const positions={left:'왼쪽',right:'오른쪽',above:'위'}
      const changes={widen:'글 영역 확대',stack:'세로 전환'}
      const layout=v.sections?.map(s=>{
        if(s.kind!=='feature')return labels[s.kind]+(s.columns?' '+s.columns+'열':'')
        const change=changes[s.quality.change]
        return '이미지 '+positions[s.layout]+(change?' ('+change+', 부족한 폭 '+s.quality.before+' → '+s.quality.after+'px)':'')
      }).join(' → ')??v.columns+'열'
      return `<figure data-size="${v.width}"><a href="${source}.html"><img width="${v.width}" height="${v.height}" src="${source}.png" alt="${c.name} ${v.width}px"></a>
      <figcaption>${v.width} × ${v.height} · ${layout} · ${v.issues.join(', ')||'경고 없음'}</figcaption></figure>`
    }).join('')
    const status=c.warnings ? '경고 '+c.warnings+'건' : i===result.best?'추천':'통과'
    // A file: link can navigate to raw JSON instead of starting a download.
    const data=Buffer.from(JSON.stringify(c.project)).toString('base64')
    return `<article class="${i===result.best&&!c.warnings?'pick':''}"><h2>${c.name}<small>${status}</small></h2>
      <p>${directions[c.name]}<br>${color}${accentAdjusted?' · 명암비 보정':''}</p>${frames}<a download="${c.name}.inkplane.json" href="data:application/json;base64,${data}">편집 파일 받기 ↓</a></article>`
  }).join('')
  return `<!doctype html><html lang="ko"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
  <title>Inkplane · 시안 비교</title><style>
  body{font:15px system-ui;color:#21212a;background:#fafafa;margin:5vw}header,h2,fieldset{display:flex;align-items:center;gap:16px;flex-wrap:wrap}
  header,h2{justify-content:space-between}h1{font-size:clamp(24px,3vw,42px);margin:0;letter-spacing:-.04em}
  fieldset{border:0;padding:0;margin:0}label{cursor:pointer}input{accent-color:#4532c6}
  .chip{display:inline-block;width:.83em;height:.83em;border-radius:50%;margin-right:.45rem;outline:1px solid #0002}
  .pick{border-color:#4532c6}.pick h2{color:#4532c6}article p{line-height:1.8;font-size:14px}
  main{margin-top:2rem;display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,320px),1fr));gap:2vw}
  article{border-top:2px solid;padding-bottom:2rem}h2{text-transform:capitalize;font-size:21px}small{font-size:14px;color:#4934ca}
  figure{margin:0;display:none}img{display:block;height:auto;max-width:100%;margin:auto;outline:1px solid #0001}
  figcaption,p{color:#525262;margin:1rem 0;overflow-wrap:anywhere}a{color:inherit;text-underline-offset:4px}
  ${rules}</style><body><header><h1>Inkplane · 시안 비교</h1><fieldset aria-label="화면 너비">${tabs}</fieldset></header>
  ${brief?`<p><strong>${brief}</strong></p>`:''}
  <p>${reason} · 측정 ${pass+1}회 · 모든 너비의 경고를 합산했습니다.</p>
  <main>${rows}</main></body></html>`
}

// Only validated page IDs and generated rule IDs appear in the local index.
function pageIndex(result,pass){
  const q=result.quality
  const changed=q.before>q.after
  const rules={heading:'제목',cardHeading:'카드 제목',body:'본문',label:'버튼 글자',buttonHeight:'버튼 높이',lastRow:'마지막 줄 카드'}
  const describe=c=>`${c.id} · ${rules[c.rule]} ${c.actual} (권장 ${c.target}${c.rule==='lastRow'?'개':'px'})`
  const links=result.views.map((v,i)=>{
    const file='pass-'+pass+'-page-'+i
    const {before,after}=v.quality
    const finding=c=>{
      const left=after.find(a=>a.id===c.id&&a.rule===c.rule)
      return `<li>${left?'확인 필요':'개선'} · ${describe(left??c)}</li>`
    }
    const preview=(path,label,cls)=>`<a class="${cls}" href="${path}.html"><img src="${path}.png" alt="${v.id} ${label}"></a>`
    const details=before.length?`<details><summary>점검 항목 ${before.length}건 · 남은 항목 ${after.length}건</summary>
      <ul>${before.map(finding).join('')}</ul></details>`:''
    return `<article><strong>${i+1} / ${v.id}</strong>
      <span>결과 ${v.width} × ${v.height} · ${v.issues.join(', ')||'배치 경고 없음'}</span>
      ${v.original?preview(file+'-before','개선 전','before'):''}
      ${preview(file,'결과',v.original?'after':'')}${details}</article>`
  })
  const data=Buffer.from(JSON.stringify(result.project)).toString('base64')
  return `<!doctype html><html lang="ko"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
  <title>Inkplane · 페이지 모음</title><style>
  body{font:16px system-ui;color:#21212a;background:#fafafa;margin:5vw}header,fieldset{display:flex;align-items:center;justify-content:space-between;gap:12px;flex-wrap:wrap}
  h1{margin:0;font-size:clamp(24px,3vw,40px);letter-spacing:-.04em}
  main{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,380px),1fr));gap:2vw;margin-top:2rem}
  a{color:inherit;text-underline-offset:4px}article{border-top:2px solid;padding:1rem 0;overflow-wrap:anywhere}
  span,details{display:block;color:#565664;font-size:14px;margin:8px 0 18px}img{width:100%;outline:1px solid #0001}
  fieldset{border:0;padding:0;margin:0;justify-content:start}summary,label{cursor:pointer}input{accent-color:#4532c6}
  .before,body:has(#prior:checked) .after{display:none}body:has(#prior:checked) .before{display:block}</style>
  <header><h1>Inkplane · 페이지 모음</h1><a download="pages.inkplane.json" href="data:application/json;base64,${data}">전체 편집 파일 받기 ↓</a></header>
  <p>측정 ${pass+1}회 · ${q.refine?'디자인 점검 '+q.before+'건 → '+q.after+'건':'디자인 제안 '+q.after+'건'} · ${result.warnings?'경고 '+result.warnings+'건을 확인하세요.':'배치 검사 통과'}</p>
  ${changed?'<fieldset aria-label="미리보기"><label><input type="radio" name="version" id="prior">개선 전</label><label><input type="radio" name="version" checked>개선 후</label></fieldset>':''}
  <main>${links.join('')}</main></html>`
}

function views(result){
  if(result.views)return result.views.map((view,i)=>({view,name:'page-'+i}))
  return result.candidates.flatMap(c=>c.views.map(view=>({view,name:c.name+'-'+view.width})))
}

async function compare(input,mode){
  let current=design(input,mode)
  for(let pass=0;pass<3;pass++){
    const feedback=[]
    const previous=views(current)
    for(const {view,name} of previous){
      const samples=await capture(view.html,0,'pass-'+pass+'-'+name,view)
      feedback.push({key:view.key,samples})
    }
    const request={...input,feedback}
    // The reference may contain private text and images. Keep it out of capture files.
    if(mode==='explore')await save('input-'+pass,request)
    const next=design(request,mode)
    const stable=views(next).every(({view},i)=>view.html===previous[i].view.html)
    const best=mode==='pages'?next:next.candidates[next.best]
    console.log({pass,stable,...(mode==='pages'?{warnings:next.warnings}:{best:next.best,warnings:next.candidates.map(c=>c.warnings)})})
    if(stable){
      const verified=best.warnings===0
      await save('result',{...next,verified,pass})
      if(mode==='pages'){
        for(const [i,v] of next.views.entries()){
          if(v.original)await capture(v.original.html,0,'pass-'+pass+'-page-'+i+'-before',v.original)
        }
        await fs.writeFile(dir+'/index.html',pageIndex(next,pass))
      }else{
        for(const c of next.candidates)await save(c.name+'.inkplane',c.project)
        await fs.writeFile(dir+'/compare.html',gallery(next,pass))
      }
      if(verified)await save('project',best.project)
      else console.log('Manual review required',best.views.map(v=>[...v.issues,...(v.quality?.after??[])]))
      return
    }
    current=next
  }
  throw Error('No stable rendering after three captures')
}

if(brief.pages!==undefined){
  await compare(brief.pages,'pages')
}else if(brief.explore!==undefined){
  await compare(brief.explore,'explore')
}else{
  await checkDesign()
}

async function checkDesign(){
  const source=brief.prompt!==undefined || brief.module!==undefined
    ? JSON.parse(design(brief).react['design.js'].slice('export default '.length,-2)) : brief
  let result=design({...source,repair:false})
  let verified=false
  for(let pass=0;pass<3;pass++){
    const measurements=[]
    for(let i=0;i<result.reports.length;i++){
      measurements.push(await capture(result.html,i,'pass-'+pass+'-'+i,result.project.frames[i]))
    }
    const input={...source,measurements,repair:true}
    await save('input-'+pass,input)
    const next=design(input)
    verified=next.html===result.html
    console.log(pass,next.reports.map(r=>({before:r.before,issues:r.issues})))
    if(verified){
      await save('result',next)
      await save('project',next.project)
      break
    }
    result=next
  }
  if(!verified) throw Error('No stable rendering after three captures')
}
