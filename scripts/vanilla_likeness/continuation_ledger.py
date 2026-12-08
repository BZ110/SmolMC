#!/usr/bin/env python3
"""Index explicit named execution evidence across complete targeted/full runs.
Never treats unselected tests or ignored reference tests as passes. Results are
historical observations tied to a particular log/build, not a new full run.
Only pass main-tree logs (not isolated mutation logs) to --run. --nocapture
logs must be sequential; totals are checked against explicit named results.
"""
import argparse, collections, hashlib, json, re
from pathlib import Path
from generate_report import classify_failure
START=re.compile(r'^test (vanilla_likeness::\S+)(?: - should panic)? \.\.\. (.*)$')
SUMMARY=re.compile(r'^test result: (?:ok|FAILED)\. (\d+) passed; (\d+) failed; (\d+) ignored;')
PANIC=re.compile(r"^thread '(vanilla_likeness::[^']+)' \(\d+\) panicked at (.+):$")
RESULT={'ok':'passed','FAILED':'failed','ignored':'ignored'}
MODULES={
'protocol::air_effects':('LivingEntity.baseTick; MobEffectUtil; ServerEntity.sendChanges','air refill/preserve/override/expiry and loss resumption'),
'items::drag_boundaries':('AbstractContainerMenu.doClick QUICK_CRAFT; getQuickCraftPlaceCount; Slot.getMaxStackSize','drag allocation and conservation'),
'items::clone_matrix':('AbstractContainerMenu.doClick CLONE; Slot.safeClone; Player.hasInfiniteMaterials; Items.java; DataComponents.COMMON_ITEM_COMPONENTS','mode, fresh authoritative cursor response, signed button boundaries, exact cap and inventory conservation'),
'blocks::cake_matrix':('CakeBlock.eat; FoodData.eat','hunger, bite progression, final removal'),
'world::invalid_motion_matrix':('ServerGamePacketListenerImpl.containsInvalidValues/handleMovePlayer; ServerboundMovePlayerPacket','finite control, each invalid field, exact disconnect reason and closure'),
'world::experience_boundaries':('ExperienceCommand; Player.giveExperiencePoints/giveExperienceLevels/getXpNeededForNextLevel; ServerPlayer.setExperiencePoints/Levels','within-level threshold, rejected setter, signed borrow, negative level clamp, exact packet/query'),
'world::score_arithmetic':('OperationArgument; ScoreboardCommand; Mth.positiveModulo','operation and both resulting scores'),
'blocks::transform_matrix':('BlockTransformer.transformBlock; data/block_transformer/axe.json','exact destination state, durability, sound routing'),
'blocks::soil_transform':('BlockTransformer.transformBlock; data/block_transformer/{hoe,shovel}.json','gate, exact destination state, durability'),
'protocol::stock_diagnostics':('BasePressurePlateBlock.checkPressed; ObserverBlock; CopperBulbBlock; FishingHook.retrieve','authoritative timing/state and client observation'),
'blocks::candle_matrix':('CandleBlock; AbstractCandleBlock; candle tag','exact state transition, adjacent placement, item count or durability (sound/event not asserted)'),
'items::pickup_boundaries':('AbstractContainerMenu.doClick PICKUP_ALL; Slot.safeTake','occupied-click gate, two-pass collection order, cap, conservation'),
'entities::animal_food_matrix':('Animal.mobInteract; canFallInLove; AgeableMob; species food tags','negative food control, one food consumed, love event, repeat rejection'),
'blocks::snow_layers':('SnowLayerBlock; BlockPlaceContext; BlockItem.place; support tags','source/adjacent state, cost, support loss'),
'protocol::statistics':('Stats.java; ServerPlayer.drop; ServerStatsCounter.sendStats; ClientboundAwardStatsPacket','exact map, item/event counts, dirty clearing, cumulative count, empty drop'),
'blocks::cauldron_matrix':('CauldronInteractions.bootStrap; fillBucket; emptyBucket; ItemUtils.createFilledResult','exact state, inventory exchange, potion component, sound; rejection control'),
'blocks::note_instruments':('NoteBlock.setInstrument; updateShape; useWithoutItem; triggerEvent; NoteBlockInstrument; Blocks.java','vertical selection, pitch wrap, sound/event, top override and covered silence'),
'items::use_selection':('ServerGamePacketListenerImpl.handleSetCarriedItem; LivingEntity.startUsingItem/stopUsingItem; ServerboundSetCarriedItemPacket','active shield use, valid/same/invalid slot, main/offhand, positive restart/release'),
'items::equip_use_matrix':('Items.java; Item.use; Equippable.swapWithEquipmentSlot; ServerPlayerGameMode.useItem; EquipmentSlot','exact hand/equipment counts/components, positive control, witness replication'),
'blocks::potted_matrix':('FlowerPotBlock.useItemOn/useWithoutItem; Blocks.java; ItemStack.consume','plant mapping, exact state, cost, no adjacent placement and occupied rejection positive control'),
'items::table_collection':('AbstractContainerMenu.doClick PICKUP_ALL; Slot.safeTake; CraftingMenu','occupied gate, signed direction, partial-first cap, exact grid/result/inventory and cursor'),
'entities::sheep_dye_matrix':('DyeItem.interactLivingEntity; DyeColor; Sheep.shear; Player.interactOn; ServerLevel.playSeededSound','exact color/sheared bits, hand/mode cost, entity-bound witness sound, actor exclusion, rejection'),
'items::creative_slot_matrix':('ServerboundSetCreativeModeSlotPacket; ServerGamePacketListenerImpl.handleSetCreativeModeSlot; InventoryMenu; LivingEntity.drop','authoritative full inventory, legal set/replace/clear, mode gate, invalid slot, exact item drops'),
'items::spyglass_use':('SpyglassItem; ItemUtils.startUsingInstantly; LivingEntity.releaseUsingItem/stopUsingItem; Player.playSound','active-use flags, positional peer sound, actor exclusion, silent cancel, release, inventory'),
'blocks::compost_matrix':('ComposterBlock; Items.java; ItemIds; context_int_provider/compostable','first/partial layer, event 1500, exact inventory, level7 gate, scheduled readiness, extraction'),
'blocks::waterlog_bucket':('BucketItem.use/emptyContents; SimpleWaterloggedBlock; SlabBlock; CandleBlock; CampfireBlock','exact waterlogged and extinguished state, inventory exchange, actor and witness sound, no stray fluid'),
'items::creative_count_matrix':('ItemStack.MAP_CODEC/createOptionalStreamCodec/validatedStreamCodec; ServerboundSetCreativeModeSlotPacket; ServerGamePacketListenerImpl.handleSetCreativeModeSlot; Connection.exceptionCaught','codec bound, per-item cap, empty count, exact mode gate, positive control, disconnect and peer response'),
}
def outcome(text):
    if text in ('ok','FAILED','ignored') or text.startswith('ignored, '):return RESULT[text.split(',')[0]]
    return None

def parse(lines):
    rows={};panics={};summary=None;pending=None;capture=None
    def add(name,value):
        if name in rows:raise ValueError(f'duplicate result {name}')
        rows[name]=value
    for raw in lines:
        line=raw.rstrip('\r\n')
        if m:=SUMMARY.match(line):
            if summary is not None:raise ValueError('multiple summaries')
            summary=tuple(map(int,m.groups()))
        if m:=START.match(line):
            name,rest=m.groups()
            if pending is not None:raise ValueError(f'interleaved/unresolved test {pending}')
            if v:=outcome(rest):add(name,v)
            else:pending=name
        elif pending and (v:=outcome(line)):
            add(pending,v);pending=None
        if m:=PANIC.match(line):
            name,location=m.groups();panics.setdefault(name,{'location':location,'excerpt':[]});capture=name
        elif capture:
            e=panics[capture]['excerpt']
            if not line.strip() or line.startswith('note: run with') or len(e)>=5:capture=None
            else:e.append(line)
    counts=collections.Counter(rows.values())
    if pending or summary is None or summary!=tuple(counts[k] for k in ('passed','failed','ignored')):
        raise ValueError(f'incomplete or misaccounted run: pending={pending} named={dict(counts)} summary={summary}')
    return rows,panics,counts

def mask(name,msg):
    module='::'.join(name.split('::')[1:3]);refs,contract=MODULES.get(module,('see original test source','later assertions unassessed'))
    if 'ENV:' in msg or 'HARNESS' in msg or 'WATCHDOG' in msg:return 'infrastructure_or_fixture_investigation',contract
    if 'MISSING FUNCTIONALITY:' in msg or 'PRECONDITION' in msg.upper():return 'blocked_precondition',contract
    if re.search(r'::stock(?:_|$)',name) or module in ('protocol::stock_reference','protocol::stock_diagnostics'):return 'stock_contract_or_fixture_investigation',contract
    if module=='world::invalid_motion_matrix' and 'exact invalid movement disconnect' in msg:return 'candidate_mismatch','disconnect reason and subsequent closure not observed'
    if module=='items::clone_matrix' and 'clone item=' in msg:return 'candidate_mismatch','exact inventory/cursor mismatch; final healthy check not reached'
    if module=='items::pickup_boundaries' and 'occupied clickable slot' in msg:return 'candidate_mismatch','two-pass traversal, capacity and final conservation (separate positive cases exist)'
    if module=='entities::animal_food_matrix' and 'accepted food consumes' in msg:return 'candidate_mismatch','love event, subsequent in-love rejection'
    if module=='blocks::transform_matrix':return 'candidate_mismatch','later durability/sound assertions (consult assertion location)'
    if module=='blocks::soil_transform':return 'candidate_mismatch','later wear assertion (consult assertion location)'
    if module=='blocks::snow_layers':return 'candidate_mismatch','later adjacent placement, cost or support-loss assertions (consult location)'
    if module=='blocks::cauldron_matrix':return 'candidate_mismatch','later inventory, component or sound assertions (consult location)'
    if module=='items::equip_use_matrix':return 'candidate_mismatch','later component preservation, positive control or witness assertions (consult location)'
    if module=='items::table_collection':return 'candidate_mismatch','later cursor/cap/conservation or occupied gate positive control (consult assertion location)'
    if module=='entities::sheep_dye_matrix' and 'witness exact dye entity sound' in msg:return 'candidate_mismatch','actor exclusion and same-color retry masked; separately executed reject_* tests isolate rejection branch'
    if module=='items::creative_slot_matrix' and 'creative direct slot exact set' in msg:return 'candidate_mismatch','replacement, survival clear gate and creative clear after exact write masked'
    if module=='items::creative_count_matrix' and 'fresh exact peer pong' in msg:return 'blocked_precondition','invalid-count injection or at-cap positive control masked; in empty-count tests final unrelated liveness check failed'
    if module=='items::creative_count_matrix' and 'count codec rejected with disconnect' in msg:return 'candidate_mismatch_or_investigate','disconnect reason, closure and peer response masked'
    if module=='items::spyglass_use':return 'candidate_mismatch','later use flags, cancellation/release and inventory checks (consult assertion location)'
    if module=='blocks::compost_matrix':return 'candidate_mismatch','later level event, inventory and scheduled/extraction checks (consult assertion location)'
    if module=='blocks::waterlog_bucket':return 'candidate_mismatch','later witness, bucket exchange, sound, drain and stray-fluid checks (consult assertion location)'
    return 'candidate_mismatch_or_investigate','later assertions unassessed; consult test and first failure'

def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--list-file',type=Path,required=True);p.add_argument('--run',type=Path,action='append',required=True);p.add_argument('--out',type=Path,required=True);a=p.parse_args()
    tests={s[:-6] for s in a.list_file.read_text().splitlines() if s.startswith('vanilla_likeness::') and s.endswith(': test')}
    hist=collections.defaultdict(list);runs=[]
    for path in a.run:
        with path.open(errors='replace') as f:rows,panics,counts=parse(f)
        if set(rows)-tests:raise ValueError(f'{path}: unregistered observed tests {set(rows)-tests}')
        with path.open('rb') as f:digest=hashlib.file_digest(f,'sha256').hexdigest()
        run_id=len(runs);runs.append({'id':run_id,'log':path.name,'sha256':digest,'counts':dict(counts),'complete_filtered_run':True})
        for name,observed in rows.items():
            entry={'run':run_id,'status':observed}
            if observed=='failed':
                d=panics.get(name,{});msg='\n'.join(d.get('excerpt',[]));entry.update(d)
                cls,blocker=classify_failure(msg);kind,masked=mask(name,msg)
                entry.update(classification_hint=cls,blocker_hint=blocker,first_failure_stage=kind,masked_or_unassessed=masked)
            hist[name].append(entry)
    records=[];totals=collections.Counter()
    for name in sorted(tests):
        module='::'.join(name.split('::')[1:3]);latest=next((r for r in reversed(hist[name]) if r['status']!='ignored'),None)
        status=latest['status'] if latest else 'ignored_only' if hist[name] else 'unobserved';totals[status]+=1
        source,contract=MODULES.get(module,(None,None));stock_case=bool(re.search(r'::stock(?:_|$)',name)) or module in ('protocol::stock_reference','protocol::stock_diagnostics')
        records.append({'test':name,'module':module,'latest_observed_status':status,'latest_execution':latest,'history':hist[name],
            'backend':'stock' if stock_case else 'smolmc_or_harness','vanilla_sources':source,'contract_scope':contract,
            'independent_approval':'awaiting_validation' if module in MODULES else 'consult_historical_VALIDATION.md',
            'stock_reference_status':'see separate exact/representative stock run evidence; no inferred approval',
            'mutation_validation':'see separate isolated mutation ledger; no inferred sensitivity',
            'reproduction_filter':f'{name} --exact'+(' --ignored' if stock_case else '')})
    data={'schema_version':'1.0','registration':len(tests),'totals_latest_observations':dict(totals),'warning':'Aggregated historical observations across different builds, NOT a complete run of the latest source; failed earlier preconditions mask later checks; candidate failures require investigation.','runs':runs,'tests':records}
    a.out.write_text(json.dumps(data,indent=2)+'\n');print(json.dumps({k:v for k,v in data.items() if k!='tests'},indent=2))
if __name__=='__main__':main()
