function workPack({add,r,t,e,c,g,s}){
  const range=(n)=>Array.from({length:n},(_,i)=>i);
  const card=(x,y,w,h)=>[r(x,y,w,h,c.line,13,s),r(x+1,y+1,w-2,h-2,c.bg,12)];
  const btn=(x,y,w,label,fill=c.accent,ink=c.onAccent)=>[r(x,y,w,32,fill,g),t(x+12,y+9,w-16,12,ink,label,true)];
  const face=(x,y,d,color,letter)=>[e(x,y,d,d,color),t(x+Math.floor(d/2)-4,y+Math.floor(d/2)-7,12,12,c.onAccent,letter,true)];

  add("Threaded Comment Reply","댓글 답글 스레드",()=>[
    ...face(24,24,32,c.accent,"M"),t(68,24,200,13,c.ink,"Mina",true),t(68,46,260,12,c.ink,"Can we ship this today?"),
    r(39,64,2,88,c.line),r(39,150,24,2,c.line),
    ...face(68,136,28,c.success,"J"),t(108,136,200,13,c.ink,"Joon",true),t(108,158,230,12,c.ink,"Yes, after review."),
    ...card(68,192,268,44),t(84,207,180,12,c.muted,"Write a reply..."),t(286,207,44,12,c.accent,"Send",true)]);
  add("Inline Margin Comment","본문 여백 댓글",()=>[
    ...range(6).map((i)=>r(24,40+i*28,i%2?152:176,8,c.line,4)),r(24,90,176,20,c.soft,4),t(28,94,164,12,c.ink,"revenue grew 40%",true),
    r(200,100,16,2,c.accent),...card(216,56,128,132),...face(228,68,24,c.danger,"R"),t(260,73,72,12,c.ink,"Ravi",true),
    t(228,104,104,12,c.ink,"Source?"),t(228,124,104,12,c.ink,"Add a link."),...btn(228,144,72,"Resolve")]);
  add("Emoji Reaction Bar","이모지 반응 막대",()=>[
    ...card(32,48,296,80),t(48,66,260,14,c.ink,"Release notes are live",true),t(48,96,260,12,c.muted,"Posted in product updates"),
    ...range(4).flatMap((i)=>[r(32+i*68,148,60,32,i?c.line:c.accent,16),r(33+i*68,149,58,30,i?c.bg:c.soft,15),
      t(42+i*68,158,48,12,c.ink,["+1 12","yay 5","eyes 3","ok 2"][i])]),
    e(308,148,32,32,c.soft),t(319,156,16,14,c.muted,"+",true)]);
  add("Mention Autocomplete","멘션 자동완성",()=>[
    ...card(40,24,280,160),t(56,38,160,12,c.muted,"People"),
    ...range(3).flatMap((i)=>[r(48,60+i*40,264,36,i?c.bg:c.soft,g),...face(56,66+i*40,24,[c.accent,c.success,c.danger][i],["S","S","S"][i]),
      t(92,71+i*40,120,13,c.ink,["Sam Lee","Sara Kim","Sol Han"][i]),t(236,71+i*40,72,12,c.muted,["Design","QA","Ops"][i])]),
    ...card(40,196,280,44),t(56,211,140,13,c.ink,"Please check @sa"),r(172,208,2,20,c.accent)]);
  add("Resolved Thread Collapse","해결된 스레드 접기",()=>[
    ...card(24,56,312,56),e(40,72,24,24,c.success),t(46,77,16,12,c.onAccent,"v",true),
    t(76,70,180,13,c.ink,"Button contrast",true),t(76,90,180,12,c.muted,"Resolved by Dana"),t(280,78,48,12,c.accent,"Show"),
    r(24,132,120,2,c.line),t(156,126,70,12,c.muted,"3 hidden"),r(232,132,104,2,c.line),
    ...card(24,156,312,56),...face(40,172,24,c.accent,"K"),t(76,170,200,13,c.ink,"Spacing looks off",true),t(76,190,200,12,c.muted,"2 replies, open")]);
  add("Code Editor Tabs","코드 편집기 탭",()=>[
    r(16,32,328,196,c.ink,12),...range(3).flatMap((i)=>[r(24+i*104,40,100,32,i?c.muted:c.bg,6),
      t(34+i*104,49,68,12,i?c.bg:c.ink,["app.ts","api.ts","ui.css"][i]),t(108+i*104,49,10,12,i?c.bg:c.muted,"x")]),
    e(94,53,6,6,c.accent),t(32,92,240,13,c.bg,"const app = createApp()"),t(32,120,240,13,c.bg,"app.use(router)"),
    t(32,148,240,13,c.bg,"app.mount(root)"),r(148,146,2,18,c.accent),t(32,200,296,12,c.line,"Ln 3, Col 16    TypeScript")]);
  add("Line Numbered Code","줄 번호 코드 보기",()=>[
    ...card(24,32,312,196),r(25,33,40,194,c.soft,12),r(66,108,268,24,c.soft),r(66,108,3,24,c.accent),
    ...range(6).flatMap((i)=>[t(40,52+i*28,16,12,c.muted,["1","2","3","4","5","6"][i]),
      t(i>0&&i<5?96:76,52+i*28,200,12,i===3?c.accent:c.ink,["function sum(list) {","let total = 0","for (const n of list)","total += n","return total","}"][i])])]);
  add("Merge Conflict Resolver","병합 충돌 해결",()=>[
    t(24,20,200,14,c.ink,"1 conflict in config",true),
    r(24,48,312,64,c.soft,g),r(24,48,4,64,c.accent,2),t(40,58,160,12,c.accent,"Current change",true),t(40,84,240,13,c.ink,"timeout: 3000"),
    r(24,120,312,64,c.soft,g),r(24,120,4,64,c.success,2),t(40,130,160,12,c.success,"Incoming change",true),t(40,156,240,13,c.ink,"timeout: 5000"),
    ...btn(24,200,96,"Keep ours"),...btn(132,200,104,"Keep theirs",c.success),...btn(248,200,88,"Both",c.soft,c.ink)]);
  add("Terminal Session","터미널 세션",()=>[
    r(24,32,312,200,c.ink,12),e(38,44,10,10,c.danger),e(54,44,10,10,c.accent),e(70,44,10,10,c.success),t(148,42,100,12,c.line,"zsh"),
    t(40,76,270,13,c.bg,"$ npm run build"),t(40,104,270,12,c.line,"compiling 248 modules"),t(40,128,270,12,c.success,"done in 1.8s"),
    t(40,160,270,13,c.bg,"$ git status"),t(40,184,270,12,c.line,"working tree clean"),t(40,208,16,12,c.bg,"$"),r(56,206,8,16,c.accent)]);
  add("Build Pipeline Graph","빌드 파이프라인",()=>[
    t(24,32,220,14,c.ink,"Pipeline #482",true),r(52,126,80,4,c.success),r(132,126,48,4,c.success),r(178,90,4,76,c.line),r(180,88,64,4,c.success),r(180,164,64,4,c.line),
    e(36,112,32,32,c.success),e(116,112,32,32,c.success),e(228,74,32,32,c.success),e(228,150,32,32,c.accent),
    r(260,88,44,4,c.line),e(304,74,32,32,c.line),t(30,152,48,12,c.ink,"Lint"),t(110,152,48,12,c.ink,"Build"),
    t(224,112,48,12,c.ink,"Unit"),t(224,190,48,12,c.accent,"E2E"),t(292,112,56,12,c.muted,"Deploy")]);
  add("Commit History Graph","커밋 그래프",()=>[
    r(39,36,3,188,c.accent),r(40,79,32,3,c.success),r(70,80,3,96,c.success),r(40,174,32,3,c.success),
    e(32,28,16,16,c.accent),e(64,100,16,16,c.success),e(64,148,16,16,c.success),e(32,208,16,16,c.accent),
    ...range(4).flatMap((i)=>[t(100,28+i*60,236,13,c.ink,["Merge search branch","Add fuzzy match","Index file names","Release 2.4"][i],true),
      t(100,48+i*60,200,12,c.muted,["a1f9c2 today","77bd10 today","3ce481 Monday","90aa2f Friday"][i])])]);
  add("Branch Selector","브랜치 선택기",()=>[
    ...card(64,16,232,228),t(80,30,180,13,c.ink,"Switch branch",true),r(76,56,208,32,c.soft,g),t(88,66,180,12,c.muted,"Find a branch"),
    ...range(4).flatMap((i)=>[e(84,112+i*32,8,8,i?c.line:c.success),t(104,109+i*32,132,12,c.ink,["main","feat/search","fix/login","docs/api"][i],!i),
      t(240,109+i*32,44,12,c.muted,["live","+4","+1","+9"][i])])]);
  add("Pull Request Checks","풀 리퀘스트 검사",()=>[
    ...card(24,16,312,228),r(40,32,56,24,c.success,12),t(52,38,40,12,c.onAccent,"Open",true),t(108,36,210,13,c.ink,"Improve cache keys",true),
    ...range(3).flatMap((i)=>[r(40,72+i*40,280,2,c.line),e(44,86+i*40,16,16,i<2?c.success:c.danger),
      t(72,88+i*40,160,12,c.ink,["Type check","Unit tests","Preview deploy"][i]),t(264,88+i*40,56,12,i<2?c.success:c.danger,i<2?"Passed":"Failed")]),
    ...btn(40,200,280,"Merging is blocked",c.soft,c.muted)]);
  add("API Request Builder","API 요청 작성기",()=>[
    r(16,32,64,36,c.success,g),t(28,44,48,12,c.onAccent,"GET",true),r(84,32,192,36,c.soft,g),t(94,44,176,12,c.ink,"/v1/projects"),...btn(280,34,64,"Send"),
    ...range(3).map((i)=>t(24+i*88,88,72,12,i?c.muted:c.accent,["Params","Headers","Body"][i],true)),r(16,108,328,2,c.line),r(24,107,48,3,c.accent),
    ...range(3).flatMap((i)=>[t(28,126+i*32,120,12,c.ink,["limit","sort","status"][i]),t(180,126+i*32,120,12,c.muted,["20","updated","active"][i]),r(16,148+i*32,328,2,c.line)]),
    e(24,224,12,12,c.success),t(44,224,200,12,c.success,"200 OK in 84 ms")]);
  add("JSON Tree Inspector","JSON 트리 탐색기",()=>[
    ...card(32,24,296,212),
    ...range(6).flatMap((i)=>{const x=[48,68,68,88,88,68][i];return [t(x,44+i*30,16,12,c.muted,["v","-","v","-","-",">"][i],true),
      t(x+20,44+i*30,80,12,c.accent,["root","id","owner","name","admin","tags"][i]),
      t(x+108,44+i*30,80,12,i===1?c.success:c.ink,["{3}","1042","{2}","Noa","true","[4]"][i])];}),r(56,66,2,156,c.line)]);
  add("Log Level Stream","로그 스트림",()=>[
    t(24,24,160,14,c.ink,"Live logs",true),e(304,28,8,8,c.success),t(316,24,32,12,c.success,"On"),
    ...range(5).flatMap((i)=>{const k=[c.accent,c.accent,c.danger,c.muted,c.accent][i];return [r(24,52+i*36,312,30,i===2?c.soft:c.bg,4),r(24,52+i*36,3,30,k),
      t(34,61+i*36,48,12,c.muted,["09:01","09:02","09:02","09:03","09:04"][i]),t(88,61+i*36,48,12,k,["INFO","INFO","ERROR","DEBUG","INFO"][i],true),
      t(144,61+i*36,188,12,c.ink,["Server started","Cache warmed","Queue timeout","Retry 1 of 3","Job complete"][i])];})]);
  add("API Key Vault","API 키 보관함",()=>[
    t(24,28,200,16,c.ink,"Secret keys",true),...btn(260,20,76,"+ New"),
    ...range(2).flatMap((i)=>[...card(24,68+i*84,312,72),t(40,82+i*84,160,13,c.ink,["Production","Staging"][i],true),
      t(40,108+i*84,180,12,c.muted,["•••• 8F2A","•••• 19QD"][i]),r(232,88+i*84,40,28,c.soft,6),t(238,96+i*84,32,12,c.accent,"Copy"),
      r(280,88+i*84,48,28,c.soft,6),t(284,96+i*84,44,12,c.danger,"Revoke")])]);
  add("Webhook Delivery Log","웹훅 전송 기록",()=>[
    ...card(16,24,148,212),...card(172,24,172,212),
    ...range(4).flatMap((i)=>[r(24,32+i*48,132,42,i===1?c.soft:c.bg,g),e(32,48+i*48,10,10,i===1?c.danger:c.success),
      t(50,39+i*48,100,12,c.ink,["user.added","file.saved","task.done","team.left"][i]),t(50,57+i*48,80,12,c.muted,["200","500","200","200"][i])]),
    t(188,40,140,13,c.danger,"500 Error",true),r(184,68,148,112,c.ink,g),t(194,80,128,12,c.bg,"{ id: 77,"),t(194,104,128,12,c.bg,"  type: file }"),...btn(188,192,104,"Redeliver")]);
  add("Feature Flag Rollout","기능 플래그 배포",()=>[
    ...card(32,32,296,196),t(48,50,180,14,c.ink,"new-editor",true),r(268,48,44,24,c.success,12),e(290,50,20,20,c.onAccent),
    t(48,80,220,12,c.muted,"Gradual rollout"),t(48,108,100,24,c.accent,"25%",true),
    ...range(20).map((i)=>e(48+(i%10)*27,148+Math.floor(i/10)*24,16,16,i<5?c.accent:c.line)),t(48,204,240,12,c.muted,"5 of 20 cohorts enabled")]);
  add("Env Variable Grid","환경 변수 표",()=>[
    ...card(16,32,328,196),r(17,33,326,36,c.soft,12),t(32,45,80,12,c.muted,"KEY",true),t(160,45,80,12,c.muted,"VALUE",true),t(280,45,48,12,c.muted,"ENV",true),
    ...range(4).flatMap((i)=>[r(17,106+i*40,326,2,c.line),t(32,82+i*40,116,12,c.ink,["API_URL","DB_POOL","LOG_LEVEL","REGION"][i],true),
      t(160,82+i*40,104,12,c.ink,["/api","10","debug","eu-1"][i]),r(276,76+i*40,52,24,c.soft,6),t(284,82+i*40,40,12,c.accent,["prod","prod","dev","all"][i])]),
    r(148,70,2,157,c.line)]);
  add("Latency Waterfall","요청 지연 폭포",()=>[
    t(24,24,220,14,c.ink,"Trace 312 ms",true),...range(4).map((i)=>r(112+i*72,52,2,184,c.line)),
    ...range(6).flatMap((i)=>[t(24,66+i*28,80,12,c.muted,["gateway","auth","query","cache","render","send"][i]),
      r([112,120,156,200,236,300][i],64+i*28,[216,36,80,24,64,28][i],16,[c.ink,c.accent,c.danger,c.success,c.accent,c.muted][i],4)])]);
  add("Uptime Status Bars","서비스 가동 현황",()=>[
    e(24,24,16,16,c.success),t(48,24,240,14,c.ink,"All systems operational",true),
    ...range(3).flatMap((i)=>[t(24,64+i*60,160,12,c.ink,["Web app","Public API","Storage"][i],true),t(272,64+i*60,64,12,c.success,["99.98%","99.91%","100%"][i]),
      ...range(24).map((j)=>r(24+j*13,84+i*60,9,24,i===1&&j===17?c.danger:c.success,3))])]);
  add("Folder Tree Explorer","폴더 탐색 트리",()=>[
    ...card(48,16,264,228),t(64,30,160,13,c.ink,"Explorer",true),r(56,142,248,28,c.soft,6),r(74,76,2,152,c.line),
    ...range(6).flatMap((i)=>{const x=[64,84,104,104,84,64][i];return [r(x,62+i*30,14,i===2||i===3||i===5?16:12,i===2||i===3||i===5?c.line:c.accent,3),
      t(x+22,62+i*30,140,12,c.ink,["src","components","Button.tsx","Modal.tsx","hooks","README.md"][i])];})]);
  add("File Grid Thumbnails","파일 격자 보기",()=>[
    t(24,20,200,14,c.ink,"Recent files",true),
    ...range(6).flatMap((i)=>{const x=24+(i%3)*108,y=48+Math.floor(i/3)*100;return [...card(x,y,96,92),r(x+8,y+8,80,48,c.soft,6),
      r(x+16,y+18,32,6,[c.accent,c.success,c.danger][i%3],3),r(x+16,y+30,56,4,c.line,2),r(x+16,y+40,44,4,c.line,2),
      t(x+10,y+66,80,12,c.ink,["Brief.doc","Budget.xls","Deck.ppt","Logo.svg","Notes.md","Demo.mp4"][i])];})]);
  add("Version History Slider","버전 기록 슬라이더",()=>[
    ...card(32,16,296,144),t(48,32,200,14,c.ink,"Proposal draft",true),...range(3).map((i)=>r(48,64+i*24,[256,224,160][i],8,c.line,4)),r(48,136,120,10,c.soft,4),
    r(40,192,280,4,c.line,2),r(40,192,190,4,c.accent,2),...range(5).map((i)=>e(36+i*68,188,12,12,i<3?c.accent:c.line)),e(218,180,28,28,c.accent),
    t(40,224,80,12,c.muted,"v1 Mon"),t(204,224,64,12,c.ink,"v4",true),t(288,224,48,12,c.muted,"Now")]);
  add("Share Permission Sheet","공유 권한 설정",()=>[
    ...card(40,12,280,236),t(56,28,200,15,c.ink,"Share this file",true),r(56,56,184,32,c.soft,g),t(66,66,160,12,c.muted,"Add people or teams"),...btn(248,56,60,"Add"),
    ...range(3).flatMap((i)=>[...face(56,104+i*36,28,[c.accent,c.success,c.danger][i],["A","B","C"][i]),
      t(96,111+i*36,100,12,c.ink,["Ari","Bo","Cam"][i]),t(236,111+i*36,76,12,c.muted,["Owner","Editor v","Viewer v"][i])]),
    r(56,212,248,2,c.line),t(56,224,160,12,c.ink,"Anyone with link"),t(264,224,40,12,c.accent,"Copy")]);
  add("Document Outline","문서 목차 탐색",()=>[
    ...card(16,16,120,228),t(28,30,96,12,c.muted,"OUTLINE",true),r(24,88,104,28,c.soft,6),r(24,88,3,28,c.accent),
    ...range(5).map((i)=>t([28,36,36,28,36][i],62+i*34,88,12,i===1?c.accent:c.ink,["Goals","Metrics","Scope","Plan","Risks"][i])),
    t(160,32,180,18,c.ink,"Metrics",true),...range(7).map((i)=>r(160,72+i*22,i%3===2?112:176,8,c.line,4))]);
  add("Rich Text Format Bubble","서식 말풍선 메뉴",()=>[
    r(32,112,296,8,c.line,4),r(96,132,168,24,c.soft,4),t(108,137,150,13,c.ink,"selected phrase"),r(32,168,264,8,c.line,4),r(32,192,192,8,c.line,4),
    r(56,48,248,44,c.ink,10,s),r(172,90,16,8,c.ink,2),...range(5).flatMap((i)=>[t(72+i*48,62,32,14,c.bg,["B","I","H1","<>","Link"][i],true)]),
    ...range(4).map((i)=>r(104+i*48,56,2,28,c.muted)),r(96,132,2,24,c.accent),r(262,132,2,24,c.accent)]);
  add("Slash Command Menu","슬래시 명령 메뉴",()=>[
    t(40,24,200,14,c.ink,"/head"),r(82,22,2,20,c.accent),...card(40,52,248,188),t(56,66,160,12,c.muted,"Basic blocks"),
    ...range(3).flatMap((i)=>[r(48,88+i*48,232,44,i?c.bg:c.soft,g),r(56,94+i*48,32,32,c.line,6),t(62,103+i*48,24,13,c.ink,["H1","H2","H3"][i],true),
      t(100,95+i*48,160,12,c.ink,["Large heading","Medium heading","Small heading"][i],true),t(100,113+i*48,160,12,c.muted,["Page title","Section","Subsection"][i])])]);
  add("Live Cursor Canvas","실시간 공동 커서",()=>[
    ...card(16,16,328,228),...range(24).map((i)=>e(48+(i%6)*52,48+Math.floor(i/6)*52,4,4,c.line)),
    r(64,80,112,72,c.soft,g),t(80,108,88,13,c.ink,"User flow"),r(208,128,104,64,c.line,g),t(224,152,80,13,c.ink,"Checkout"),
    r(176,140,32,3,c.muted),e(150,136,10,10,c.accent),r(160,146,56,24,c.accent,6),t(170,152,40,12,c.onAccent,"Yuna"),
    e(276,88,10,10,c.success),r(286,98,48,24,c.success,6),t(294,104,36,12,c.onAccent,"Leo")]);
  add("Gantt Dependency Chart","간트 의존 관계",()=>[
    ...range(5).flatMap((i)=>[t(96+i*52,20,32,12,c.muted,["W1","W2","W3","W4","W5"][i]),r(92+i*52,40,2,200,c.line)]),
    ...range(4).flatMap((i)=>[t(16,62+i*48,72,12,c.ink,["Research","Design","Build","Launch"][i]),
      r([96,144,208,304][i],56+i*48,[64,80,112,40][i],24,[c.success,c.accent,c.accent,c.danger][i],6)]),
    r(148,80,2,36,c.muted),r(214,128,2,36,c.muted),r(310,176,2,32,c.muted)]);
  add("Sprint Burndown","스프린트 번다운",()=>[
    t(24,20,200,14,c.ink,"Sprint 18",true),t(264,20,80,12,c.accent,"21 pts left"),r(40,52,2,176,c.muted),r(40,228,296,2,c.muted),
    ...range(15).map((i)=>e(48+i*19,60+i*11,4,4,c.line)),
    ...range(6).flatMap((i)=>[r(56+i*40,[60,72,108,112,148,164][i],36,3,c.accent),e(88+i*40,[57,69,105,109,145,161][i],8,8,c.accent)]),
    t(40,240,64,12,c.muted,"Day 1"),t(288,240,56,12,c.muted,"Day 10")]);
  add("Priority Matrix","우선순위 사분면",()=>[
    ...range(4).flatMap((i)=>{const x=32+(i%2)*152,y=28+Math.floor(i/2)*108;return [r(x,y,144,100,i?c.line:c.soft,10),r(x+1,y+1,142,98,i?c.bg:c.soft,9),
      t(x+12,y+12,120,12,[c.danger,c.accent,c.success,c.muted][i],["Do first","Schedule","Delegate","Drop"][i],true),
      r(x+12,y+40,[112,96,88,64][i],20,c.line,4),r(x+12,y+68,[80,72,104,48][i],20,c.line,4)];}),
    t(132,244,110,12,c.muted,"Urgency")]);
  add("Milestone Roadmap","마일스톤 로드맵",()=>[
    t(24,24,200,16,c.ink,"2027 roadmap",true),r(24,128,312,4,c.line,2),r(24,128,128,4,c.accent,2),
    ...range(4).flatMap((i)=>{const x=40+i*80,up=i%2===0;return [e(x,120,20,20,i<2?c.accent:c.line),r(x+9,up?96:140,2,24,c.line),
      t(x-16,up?56:176,64,12,c.ink,["Alpha","Beta","Launch","Scale"][i],true),t(x-16,up?76:196,56,12,c.muted,["Q1","Q2","Q3","Q4"][i])];})]);
  add("Issue Detail Header","이슈 상세 머리글",()=>[
    t(24,32,80,12,c.muted,"OPS-214"),t(24,56,312,18,c.ink,"Upload fails on retry",true),
    r(24,96,100,28,c.soft,14),t(34,104,84,12,c.accent,"In progress"),r(132,96,64,28,c.danger,14),t(150,104,40,12,c.onAccent,"High"),
    r(24,140,312,2,c.line),...range(3).flatMap((i)=>[t(24,158+i*28,88,12,c.muted,["Assignee","Due","Sprint"][i]),
      t(128,158+i*28,160,12,c.ink,["Hana Seo","Jan 12","Sprint 18"][i],true)]),...face(304,154,24,c.success,"H")]);
  add("Notification Digest Groups","알림 묶음 요약",()=>[
    t(32,16,200,16,c.ink,"Daily digest",true),
    ...range(3).flatMap((i)=>{const y=48+i*68;return [r(48,y+16,264,44,c.line,10),r(40,y+8,280,46,c.soft,10),...card(32,y,296,48),
      r(44,y+10,28,28,[c.accent,c.success,c.danger][i],g),t(52,y+17,16,12,c.onAccent,["C","F","M"][i],true),
      t(84,y+10,180,12,c.ink,["Comments","File changes","Mentions"][i],true),t(84,y+28,180,12,c.muted,["in 3 documents","in Design folder","from 2 teammates"][i]),
      t(292,y+18,28,13,c.accent,["8","5","2"][i],true)];})]);
  add("Quiet Hours Schedule","방해 금지 시간",()=>[
    ...card(32,20,296,220),t(48,38,180,15,c.ink,"Quiet hours",true),r(268,36,44,24,c.accent,12),e(290,38,20,20,c.onAccent),
    t(48,76,80,22,c.ink,"22:00",true),t(168,82,24,12,c.muted,"to"),t(240,76,80,22,c.ink,"07:00",true),
    r(48,120,264,16,c.line,g),r(48,120,80,16,c.accent,g),r(268,120,44,16,c.accent,g),
    ...range(7).flatMap((i)=>[e(48+i*39,164,28,28,i<5?c.soft:c.line),t(58+i*39,172,14,12,i<5?c.accent:c.muted,["M","T","W","T","F","S","S"][i],true)]),
    t(48,212,240,12,c.muted,"Urgent alerts still arrive")]);
  add("Inbox Snooze Menu","알림 다시 알림 메뉴",()=>[
    r(16,40,328,56,c.soft,g),r(16,40,56,56,c.accent,g),t(28,62,44,12,c.onAccent,"Later",true),t(88,52,200,13,c.ink,"Review the contract",true),t(88,74,200,12,c.muted,"From legal team"),
    ...card(72,108,216,136),...range(3).flatMap((i)=>[t(88,124+i*42,104,12,c.ink,["This evening","Tomorrow","Next week"][i]),
      t(216,124+i*42,60,12,c.muted,["18:00","09:00","Mon"][i]),r(88,146+i*42,184,2,c.line)])]);
  add("Meeting Video Grid","화상 회의 격자",()=>[
    ...range(4).flatMap((i)=>{const x=16+(i%2)*168,y=16+Math.floor(i/2)*116;return [r(x,y,160,108,i===1?c.success:c.ink,12),r(x+3,y+3,154,102,c.ink,10),
      e(x+60,y+22,40,40,[c.accent,c.success,c.danger,c.muted][i]),r(x+56,y+64,48,20,[c.accent,c.success,c.danger,c.muted][i],10),
      r(x+8,y+84,64,18,c.muted,4),t(x+14,y+87,52,12,c.bg,["You","Iris","Theo","Nia"][i])];})]);
  add("Call Control Dock","통화 조작 독",()=>[
    t(104,48,180,18,c.ink,"Design review",true),t(152,82,80,14,c.muted,"24:08"),e(124,82,12,12,c.danger),
    ...range(3).flatMap((i)=>[...face(128+i*40,116,48,[c.accent,c.success,c.muted][i],["E","F","G"][i])]),
    r(32,188,296,56,c.ink,28),...range(4).flatMap((i)=>[e(48+i*56,196,40,40,c.muted),t(56+i*56,210,28,12,c.bg,["Mic","Cam","Cast","Chat"][i])]),
    r(272,196,44,40,c.danger,20),t(282,210,30,12,c.onAccent,"End",true)]);
  add("Agenda Time Boxes","회의 안건 타임박스",()=>[
    t(24,20,180,16,c.ink,"Agenda",true),t(272,22,64,12,c.muted,"45 min"),
    ...range(4).flatMap((i)=>{const y=[52,88,156,204][i],h=[28,60,40,36][i];return [t(24,y+6,40,12,c.muted,["5m","20m","12m","8m"][i]),
      r(72,y,264,h,c.soft,6),r(72,y,4,h,[c.success,c.accent,c.danger,c.muted][i],2),t(88,y+8,232,12,c.ink,["Check in","Roadmap decisions","Open risks","Next steps"][i],true)];})]);
  add("Availability Overlap","참석 가능 시간 비교",()=>[
    t(24,20,240,14,c.ink,"Find a shared time",true),
    ...range(4).flatMap((i)=>[t(24,66+i*36,56,12,c.ink,["Kai","Lina","Omar","Pia"][i]),
      ...range(8).map((j)=>r(88+j*31,60+i*36,27,24,(i*3+j)%5===0&&j!==4?c.line:c.success,4))]),
    r(210,52,31,152,c.accent,4),r(213,56,25,144,c.soft,3),...range(4).map((i)=>t(88+i*62,216,32,12,c.muted,["9","11","13","15"][i]))]);
  add("Meeting Poll","회의 투표",()=>[
    ...card(40,16,280,228),t(56,32,240,14,c.ink,"Best day for the demo?",true),
    ...range(3).flatMap((i)=>[r(56,68+i*48,248,36,c.line,g),r(56,68+i*48,[176,104,48][i],36,c.soft,g),e(66,78+i*48,16,16,i?c.bg:c.accent),
      t(92,80+i*48,140,12,c.ink,["Tuesday","Wednesday","Friday"][i],!i),t(264,80+i*48,36,12,c.muted,["58%","31%","11%"][i])]),
    t(56,220,200,12,c.muted,"19 votes, ends soon")]);
  add("Transcript Speaker Lines","회의록 화자 기록",()=>[
    r(16,16,328,36,c.soft,g),e(28,28,12,12,c.danger),t(48,28,100,12,c.ink,"Recording"),
    ...range(20).map((i)=>r(176+i*8,34-((i*5)%12),4,4+((i*5)%12)*2,c.accent,2)),
    ...range(3).flatMap((i)=>{const y=68+i*60;return [t(16,y,44,12,c.muted,["00:12","00:41","01:05"][i]),r(68,y,3,44,[c.accent,c.success,c.danger][i]),
      t(80,y,120,12,[c.accent,c.success,c.danger][i],["Uma","Vic","Wes"][i],true),t(80,y+24,260,13,c.ink,["Let us start with scope.","The beta is on track.","I will own the follow up."][i])];})]);
  add("Team Org Chart","팀 조직도",()=>[
    ...card(116,20,128,56),...face(128,34,28,c.accent,"L"),t(164,42,72,12,c.ink,"Lead",true),
    r(179,76,2,40,c.line),r(60,116,242,2,c.line),
    ...range(3).flatMap((i)=>{const x=60+i*120;return [r(x,116,2,32,c.line),...card(x-44,148,92,88),...face(x-14,160,32,[c.success,c.danger,c.muted][i],["P","D","Q"][i]),
      t(x-30,208,68,12,c.ink,["Product","Design","Quality"][i])];})]);
  add("Role Permission Matrix","역할 권한 표",()=>[
    ...card(16,32,328,196),...range(3).map((i)=>t(148+i*64,48,56,12,c.ink,["Admin","Editor","Guest"][i],true)),
    ...range(4).flatMap((i)=>[r(24,72+i*38,312,2,c.line),t(32,86+i*38,100,12,c.ink,["View","Edit","Invite","Billing"][i]),
      ...range(3).map((j)=>{const on=j===0||(j===1&&i<2)||(j===2&&i===0);return r(160+j*64,82+i*38,20,20,on?c.accent:c.line,5);})])]);
  add("Member Invite Pending","초대 대기 목록",()=>[
    t(24,24,220,16,c.ink,"Pending invites",true),r(264,20,72,28,c.soft,14),t(278,28,56,12,c.accent,"2 open"),
    ...range(2).flatMap((i)=>{const y=64+i*88;return [...card(24,y,312,76),e(40,y+18,40,40,c.line),e(44,y+22,32,32,c.bg),t(56,y+31,12,14,c.muted,"?"),
      t(92,y+16,140,12,c.ink,["Guest editor","Contractor"][i],true),t(92,y+36,140,12,c.muted,["Sent 2 days ago","Expires tomorrow"][i]),
      t(248,y+18,72,12,c.accent,"Resend"),t(248,y+44,72,12,c.danger,"Cancel")];})]);
  add("Workload Capacity","팀 업무 부하",()=>[
    t(24,20,200,14,c.ink,"Team capacity",true),r(256,44,2,184,c.danger),t(236,236,48,12,c.danger,"100%"),
    ...range(4).flatMap((i)=>{const y=52+i*46;return [...face(24,y,32,[c.accent,c.success,c.danger,c.muted][i],["R","S","T","U"][i]),
      r(68,y+8,268,16,c.soft,g),r(68,y+8,[144,176,252,96][i],16,i===2?c.danger:c.accent,g),t(68,y+28,160,12,c.muted,["6 of 8 tasks","7 of 8 tasks","11 of 8 tasks","4 of 8 tasks"][i])];})]);
  add("Presence Roster","접속 상태 명단",()=>[
    ...card(80,16,200,228),t(96,30,120,13,c.ink,"Online - 3",true),
    ...range(5).flatMap((i)=>{const y=56+i*36;return [...face(96,y,28,c.muted,["A","J","M","N","Z"][i]),e(114,y+18,12,12,[c.success,c.success,c.success,c.danger,c.line][i]),
      t(136,y+1,120,12,c.ink,["Aria","Jude","Mack","Neo","Zia"][i],true),t(136,y+17,120,12,c.muted,["Editing","In a call","Available","Busy","Away"][i])];})]);
  add("Standup Update Card","데일리 스탠드업",()=>[
    ...card(32,12,296,236),...face(48,28,36,c.accent,"O"),t(96,30,160,13,c.ink,"Oli Ward",true),t(96,50,160,12,c.muted,"Today, 09:30"),
    ...range(3).flatMap((i)=>{const y=80+i*52;return [r(48,y,4,40,[c.success,c.accent,c.danger][i],2),
      t(64,y,160,12,[c.success,c.accent,c.danger][i],["Done","Doing","Blocked"][i],true),t(64,y+22,240,12,c.ink,["Shipped the search fix","Writing migration guide","Waiting on API access"][i])];})]);
}
