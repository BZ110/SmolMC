//! Reference port of vanilla hunger/health bookkeeping, used to compute
//! expected SetHealth streams. It is a line-by-line port of vanilla code,
//! never of SmolMC code:
//! - `world/food/FoodData.java` `tick`, `add`, `eat`, `addExhaustion`
//! - `world/entity/LivingEntity.java` `heal`, `setHealth` (clamp to
//!   `[0, maxHealth]`), `isHurt` (`health > 0 && health < maxHealth`)
//! - `server/level/ServerPlayer.java` `doTick`: SetHealth is sent iff
//!   `health != lastSentHealth || food != lastSentFood ||
//!   (saturation == 0) != lastFoodSaturationZero`, carrying the values after
//!   `foodData.tick`.
//! - Starvation (`FoodData.tick`, food <= 0): every 80 ticks, damage 1.0 if
//!   `health > 10 || HARD || (health > 1 && NORMAL)`. The server is EASY.
//!   `starve` bypasses effects (tags/damage_type/bypasses_effects.json), has
//!   exhaustion 0.0 (damage_type/starve.json) and no difficulty scaling
//!   (no causing entity).
//! All arithmetic is `f32`, as in vanilla.
#[derive(Clone, Debug)]
pub struct Food {
    pub health: f32,
    pub max_health: f32,
    pub food: i32,
    pub saturation: f32,
    pub exhaustion: f32,
    pub timer: i32,
    pub natural_regen: bool,
    last_health: f32,
    last_food: i32,
    last_sat_zero: bool,
    /// Ticks (1-based) at which starvation damage was dealt.
    pub starve_hits: Vec<u32>,
    tick_no: u32,
}
impl Food {
    /// State at the moment the trigger happens (between ticks). `synced` is
    /// what the client was last told: (health, food, saturation).
    pub fn new(
        health: f32,
        food: i32,
        saturation: f32,
        exhaustion: f32,
        synced: (f32, i32, f32),
    ) -> Self {
        Self {
            health,
            max_health: 20.0,
            food,
            saturation,
            exhaustion,
            timer: 0,
            natural_regen: true,
            last_health: synced.0,
            last_food: synced.1,
            last_sat_zero: synced.2 == 0.0,
            starve_hits: Vec::new(),
            tick_no: 0,
        }
    }
    pub fn add_exhaustion(&mut self, amount: f32) {
        self.exhaustion = (self.exhaustion + amount).min(40.0);
    }
    /// `FoodData.eat(FoodProperties)` → `add(nutrition, saturation)`.
    pub fn eat(&mut self, nutrition: i32, saturation: f32) {
        self.food = (nutrition + self.food).clamp(0, 20);
        self.saturation = (saturation + self.saturation).clamp(0.0, self.food as f32);
    }
    pub fn heal(&mut self, amount: f32) {
        if self.health > 0.0 {
            self.health = (self.health + amount).clamp(0.0, self.max_health);
        }
    }
    fn is_hurt(&self) -> bool {
        self.health > 0.0 && self.health < self.max_health
    }
    /// One `FoodData.tick` (EASY), then the `doTick` SetHealth check.
    pub fn tick(&mut self) -> Option<(f32, i32, f32)> {
        self.tick_no += 1;
        if self.exhaustion > 4.0 {
            self.exhaustion -= 4.0;
            if self.saturation > 0.0 {
                self.saturation = (self.saturation - 1.0).max(0.0);
            } else {
                self.food = (self.food - 1).max(0);
            }
        }
        if self.natural_regen && self.saturation > 0.0 && self.is_hurt() && self.food >= 20 {
            self.timer += 1;
            if self.timer >= 10 {
                let spent = self.saturation.min(6.0);
                self.heal(spent / 6.0);
                self.add_exhaustion(spent);
                self.timer = 0;
            }
        } else if self.natural_regen && self.food >= 18 && self.is_hurt() {
            self.timer += 1;
            if self.timer >= 80 {
                self.heal(1.0);
                self.add_exhaustion(6.0);
                self.timer = 0;
            }
        } else if self.food <= 0 {
            self.timer += 1;
            if self.timer >= 80 {
                if self.health > 10.0 {
                    self.health = (self.health - 1.0).clamp(0.0, self.max_health);
                    self.starve_hits.push(self.tick_no);
                }
                self.timer = 0;
            }
        } else {
            self.timer = 0;
        }
        self.sync()
    }
    /// The `doTick` SetHealth condition alone (for ticks where only health
    /// changed outside `FoodData.tick`).
    pub fn sync(&mut self) -> Option<(f32, i32, f32)> {
        let sat_zero = self.saturation == 0.0;
        if self.health != self.last_health
            || self.food != self.last_food
            || sat_zero != self.last_sat_zero
        {
            self.last_health = self.health;
            self.last_food = self.food;
            self.last_sat_zero = sat_zero;
            Some((self.health, self.food, self.saturation))
        } else {
            None
        }
    }
    /// Runs `ticks` ticks and returns the SetHealth packets as
    /// (tick offset 1-based, health, food, saturation).
    pub fn run(&mut self, ticks: u32) -> Vec<(u64, f32, i32, f32)> {
        let mut out = Vec::new();
        for k in 1..=ticks {
            if let Some((h, f, s)) = self.tick() {
                out.push((u64::from(k), h, f, s));
            }
        }
        out
    }
}

/// `FoodConstants.saturationByModifier`: `(float) nutrition * modifier * 2.0F`,
/// applied by `FoodProperties.Builder.build`.
pub fn saturation(nutrition: i32, modifier: f32) -> f32 {
    nutrition as f32 * modifier * 2.0
}
