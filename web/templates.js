const templates = (() => {
 const make = (width, height, background, layers) => ({
  version: 1, width, height, background, layers
 })
 const layer = (kind, x, y, w, h, color, text = '', bold = false, stroke = 0) =>
  ({ kind, x, y, w, h, color, text, bold, stroke })
 const rect = (x, y, w, h, color, stroke = 0) =>
  layer('rect', x, y, w, h, color, '', false, stroke)
 const ellipse = (x, y, w, h, color, stroke = 0) =>
  layer('ellipse', x, y, w, h, color, '', false, stroke)
 const text = (x, y, w, h, color, value, bold = false) =>
  layer('text', x, y, w, h, color, value, bold)

 return [
  ['Solar Exhibition', () => make(800, 1000, '#f3ebda', [
   rect(48, 46, 704, 3, '#222222'),
   text(48, 64, 420, 22, '#222222', 'ARTS AND SCIENCE  /  01', true),
   text(48, 125, 704, 106, '#222222', 'SOLAR', true),
   text(48, 225, 704, 106, '#222222', 'FORMS', true),
   ellipse(138, 352, 524, 524, '#e96038'),
   ellipse(203, 417, 394, 394, '#f3ebda', 7),
   ellipse(284, 498, 232, 232, '#f7b53b'),
   text(48, 914, 440, 24, '#222222', 'A STUDY IN LIGHT AND SPACE', true),
   text(48, 953, 600, 19, '#222222', 'MAY 12 — JUNE 28    /    GALLERY 04')
  ])],
  ['Night Market', () => make(800, 1000, '#17243c', [
   rect(40, 40, 720, 920, '#f7d66d', 4),
   ellipse(390, 120, 300, 300, '#f7d66d'),
   ellipse(450, 120, 300, 300, '#17243c'),
   text(75, 90, 320, 22, '#f7d66d', 'AFTER HOURS  /  2026', true),
   text(70, 385, 660, 105, '#ffffff', 'NIGHT', true),
   text(70, 490, 660, 105, '#ffffff', 'MARKET', true),
   rect(75, 642, 650, 3, '#f7d66d'),
   text(75, 680, 600, 30, '#f7d66d', 'FOOD  •  MUSIC  •  MAKERS', true),
   text(75, 748, 600, 25, '#ffffff', 'FRIDAY  /  6 PM — LATE'),
   text(75, 798, 600, 25, '#ffffff', 'RIVER STREET COURTYARD')
  ])],
  ['Fresh Notes', () => make(1080, 1080, '#e7f0df', [
   rect(54, 54, 972, 972, '#285747', 3),
   ellipse(670, 100, 280, 280, '#d2e683'),
   ellipse(744, 174, 132, 132, '#285747'),
   text(85, 88, 500, 26, '#285747', 'THE WEEKLY EDIT  /  08', true),
   text(78, 280, 840, 112, '#285747', 'Fresh', true),
   text(78, 390, 840, 112, '#285747', 'notes.', true),
   rect(84, 570, 912, 4, '#285747'),
   text(84, 620, 800, 38, '#285747', 'Small ideas for a brighter day', true),
   text(84, 690, 780, 27, '#285747', 'Make room for something new.'),
   rect(84, 865, 260, 76, '#285747'),
   text(112, 887, 210, 29, '#ffffff', 'READ MORE', true)
  ])],
  ['Studio Launch', () => make(1080, 1080, '#e95a49', [
   rect(55, 55, 970, 970, '#fff5e9', 4),
   ellipse(640, 180, 300, 300, '#f6c55b'),
   ellipse(720, 260, 140, 140, '#e95a49'),
   text(90, 95, 550, 25, '#fff5e9', 'INTRODUCING  /  STUDIO DAY', true),
   text(85, 270, 550, 100, '#fff5e9', 'MAKE', true),
   text(85, 375, 550, 100, '#fff5e9', 'SPACE', true),
   text(90, 595, 850, 34, '#fff5e9', 'A new place for good ideas.', true),
   rect(90, 705, 900, 3, '#fff5e9'),
   text(90, 750, 740, 27, '#fff5e9', 'OPENING THIS SUMMER'),
   text(90, 915, 740, 23, '#fff5e9', 'CREATE  /  CONNECT  /  REPEAT', true)
  ])],
  ['Focus Dashboard', () => make(1200, 800, '#eff1f7', [
   rect(0, 0, 220, 800, '#202740'),
   text(30, 40, 170, 28, '#ffffff', 'FOCUS.', true),
   text(30, 140, 165, 21, '#c7cde0', 'OVERVIEW', true),
   text(30, 193, 165, 21, '#c7cde0', 'PROJECTS'),
   text(30, 246, 165, 21, '#c7cde0', 'CALENDAR'),
   text(270, 55, 700, 44, '#202740', 'Good morning, Alex', true),
   text(270, 112, 600, 23, '#68718a', 'Here is your work at a glance.'),
   rect(270, 180, 265, 160, '#ffffff'),
   rect(555, 180, 265, 160, '#ffffff'),
   rect(840, 180, 265, 160, '#ffffff'),
   text(295, 207, 210, 21, '#68718a', 'IN PROGRESS', true),
   text(295, 255, 200, 48, '#202740', '08', true),
   text(580, 207, 210, 21, '#68718a', 'COMPLETED', true),
   text(580, 255, 200, 48, '#202740', '24', true),
   text(865, 207, 210, 21, '#68718a', 'UP NEXT', true),
   text(865, 255, 200, 48, '#202740', '03', true),
   rect(270, 380, 835, 315, '#ffffff'),
   text(300, 410, 500, 28, '#202740', 'This week', true),
   rect(300, 485, 760, 3, '#eff1f7'),
   ellipse(300, 520, 24, 24, '#7085ed'),
   text(344, 518, 560, 24, '#202740', 'Review the new direction'),
   ellipse(300, 590, 24, 24, '#d3d9e8'),
   text(344, 588, 560, 24, '#202740', 'Prepare the project update')
  ])],
  ['Product Landing', () => make(1200, 800, '#f8f7f3', [
   text(55, 45, 200, 30, '#222c35', 'MORROW', true),
   text(750, 51, 300, 20, '#222c35', 'PRODUCT    ABOUT    JOURNAL'),
   rect(1040, 35, 105, 48, '#222c35'),
   text(1054, 49, 80, 18, '#ffffff', 'SIGN IN', true),
   text(65, 210, 530, 68, '#222c35', 'Make time', true),
   text(65, 278, 530, 68, '#222c35', 'for better.', true),
   text(68, 390, 490, 25, '#69767a', 'A little more focus, every day.'),
   rect(68, 470, 210, 64, '#d7e991'),
   text(95, 490, 165, 24, '#222c35', 'GET STARTED', true),
   rect(700, 145, 400, 500, '#d7e991'),
   ellipse(750, 195, 300, 300, '#779a89'),
   rect(800, 435, 200, 145, '#f8f7f3'),
   text(825, 480, 150, 26, '#222c35', 'DAY ONE', true),
   text(68, 700, 800, 20, '#69767a', 'DESIGNED FOR THE WAY YOU WORK')
  ])],
  ['Jazz Sessions', () => make(800, 1000, '#f2c85b', [
   rect(45, 45, 710, 910, '#242123', 4),
   rect(85, 140, 135, 600, '#242123'),
   rect(240, 220, 135, 520, '#db5346'),
   rect(395, 110, 135, 630, '#242123'),
   rect(550, 290, 135, 450, '#db5346'),
   ellipse(105, 160, 95, 95, '#f2c85b'),
   ellipse(415, 130, 95, 95, '#f2c85b'),
   text(85, 55, 630, 28, '#242123', 'LIVE AT THE CORNER ROOM', true),
   rect(70, 590, 660, 180, '#f2c85b'),
   text(85, 610, 630, 94, '#242123', 'JAZZ', true),
   text(85, 780, 620, 36, '#242123', 'SESSIONS  /  EVERY THURSDAY', true),
   text(85, 855, 620, 24, '#242123', 'DOORS 7 PM  •  MUSIC 8 PM')
  ])],
  ['Weekend Workshop', () => make(800, 1000, '#e6e1f4', [
   ellipse(95, 95, 610, 610, '#8a72cb'),
   ellipse(150, 150, 500, 500, '#e6e1f4'),
   ellipse(225, 225, 350, 350, '#c1e2cf'),
   text(75, 58, 650, 24, '#29253e', 'THE MAKING CLUB  /  WORKSHOP 03', true),
   rect(55, 490, 690, 238, '#29253e'),
   text(85, 515, 630, 70, '#ffffff', 'MAKE IT', true),
   text(85, 590, 630, 70, '#ffffff', 'TOGETHER', true),
   text(75, 775, 650, 30, '#29253e', 'A weekend of hands-on ideas', true),
   text(75, 835, 650, 24, '#29253e', 'SATURDAY 10 AM — 4 PM'),
   text(75, 885, 650, 24, '#29253e', 'ALL MATERIALS INCLUDED')
  ])],
  ['Reading List', () => make(1080, 1080, '#f6f1e9', [
   rect(50, 50, 980, 980, '#333b35', 3),
   text(90, 90, 800, 26, '#333b35', 'THE SUNDAY LIST  /  ISSUE 04', true),
   text(85, 170, 900, 83, '#333b35', 'Good reads', true),
   text(90, 280, 800, 28, '#6c776c', 'Three ideas to take into the week.'),
   rect(90, 370, 900, 3, '#333b35'),
   ellipse(90, 420, 70, 70, '#e4b569'),
   text(185, 428, 700, 34, '#333b35', '01  The art of paying attention', true),
   rect(90, 530, 900, 3, '#c8c8bd'),
   ellipse(90, 580, 70, 70, '#a8c6ac'),
   text(185, 588, 700, 34, '#333b35', '02  A slower kind of progress', true),
   rect(90, 690, 900, 3, '#c8c8bd'),
   ellipse(90, 740, 70, 70, '#b9acd4'),
   text(185, 748, 700, 34, '#333b35', '03  Making room for curiosity', true),
   text(90, 950, 700, 22, '#6c776c', 'SAVE THIS LIST FOR LATER', true)
  ])],
  ['Event Ticket', () => make(1200, 600, '#eee9df', [
   rect(45, 45, 1110, 510, '#1f4c49'),
   rect(865, 45, 290, 510, '#d5e7b8'),
   text(90, 85, 650, 24, '#d5e7b8', 'FIELD NOTES  /  LIVE', true),
   text(85, 170, 720, 75, '#ffffff', 'IDEAS IN', true),
   text(85, 250, 720, 75, '#ffffff', 'MOTION', true),
   rect(90, 380, 700, 3, '#d5e7b8'),
   text(90, 415, 680, 26, '#ffffff', 'A DAY OF TALKS AND CONVERSATION'),
   text(90, 465, 680, 23, '#d5e7b8', 'OCTOBER 18  /  THE GREENHOUSE'),
   text(900, 95, 220, 23, '#1f4c49', 'ADMIT ONE', true),
   ellipse(910, 190, 200, 200, '#1f4c49'),
   ellipse(960, 240, 100, 100, '#d5e7b8'),
   text(900, 450, 220, 24, '#1f4c49', 'DOORS  09:30', true)
  ])]
 ]
})()

document.getElementById('templates').onclick=()=>{
 const gallery=$('gallery')
 if(!gallery.children.length)for(const [name,make] of templates){
  const button=document.createElement('button'),thumb=document.createElement('canvas')
  const frame=make(),scale=Math.min(336/frame.width,272/frame.height)
  thumb.width=Math.round(frame.width*scale)
  thumb.height=Math.round(frame.height*scale)
  const c=thumb.getContext('2d')
  c.scale(scale,scale)
  render(c,null,frame)
  button.append(thumb,name)
  button.onclick=()=>{
   $('library').close()
   replaceDocument(make(),name)
  }
  gallery.append(button)
 }
 $('library').showModal()
}
