const assert=require('node:assert/strict')
const {createPlugin}=require('../web/plugin-sdk.js')
const set={rotation:-45,flipX:true,flipY:false,gradient:'#00aaff'}
assert.deepEqual(createPlugin('Tilt',set).set,set)
for(const input of [{rotation:361},{rotation:-361},{rotation:0.5},{flipY:1},{flipX:'true'},{gradient:'#abc'},{script:'x'}])assert.throws(()=>createPlugin('Bad',input))
const typography={tracking:-2,alignText:'center',font:'serif'}
assert.deepEqual(createPlugin('Title',typography).set,typography)
for(const input of [{tracking:-101},{font:'url(x)'},{alignText:'none'}])assert.throws(()=>createPlugin('Bad',input))
for(const set of [{fontSize:1,leading:50},{fontSize:1024,leading:300}])assert.deepEqual(createPlugin('Type',set).set,set)
for(const set of [{fontSize:0},{fontSize:1025},{leading:49},{leading:301},{leading:50.5}])assert.throws(()=>createPlugin('Bad',set))
