//! Pack-exported map identity and bounded packet consistency before bind.
//! This validates input agreement; a profile is not native gameplay acceptance.
use crate::{
    ActorProfile, FixturePin, Reply,
    room::PlayerId,
    terrain::{BIG_BATTLE_SIZE, STANDARD_SIZE},
};
use kr_wire::{Width, kr00967 as wire, read_uint};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, HashMap},
    io,
};

#[derive(Deserialize)]
#[cfg_attr(test, derive(Clone))]
pub(crate) struct Profile {
    name: String,
    map_code: u16,
    width: u8,
    height: u8,
    spawns: Vec<[u8; 2]>,
    scripted: bool,
    payload_sha256: String,
    #[serde(default)]
    adapter: Option<String>,
    #[serde(default)]
    disable_bombs: bool,
    #[serde(default)]
    drops: Vec<(String, u32)>,
    #[serde(default)]
    pack_items: Option<BTreeMap<String, u32>>,
}

impl FixturePin {
    /// Check a pinned map profile's admission before room packet validation.
    pub fn validate_map_profile(&self) -> io::Result<()> {
        Profile::load(self).map(|_| ())
    }
}

fn error() -> io::Error {
    io::Error::other("inconsistent or unsupported pack map profile")
}
fn number(bytes: &[u8], width: Width) -> io::Result<u64> {
    read_uint(bytes, width).map_err(io::Error::other)
}
fn stream(body: &[u8]) -> io::Result<(Vec<u8>, usize)> {
    let size = number(body.get(..4).ok_or_else(error)?, Width::U32)? as usize;
    if !(6..=65_535).contains(&size) {
        return Err(error());
    }
    let end = 4 + size;
    let decoded = wire::decode_bytes(body.get(4..end).ok_or_else(error)?)?;
    if decoded[0] != 24
        || u32::from_le_bytes(decoded[1..5].try_into().expect("bounded")) as usize != size - 5
    {
        return Err(error());
    }
    Ok((decoded, end))
}
fn adler_zero(bytes: &[u8]) -> u32 {
    let (mut a, mut b) = (0_u32, 0_u32);
    for byte in bytes {
        a = (a + u32::from(*byte)) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}
impl Profile {
    fn grid_size(&self) -> (u8, u8) {
        (self.width, self.height)
    }

    fn is_f1e(&self) -> bool {
        self.adapter.as_deref() == Some("f1e-adapter-r1")
    }

    fn supported(&self) -> bool {
        match self.adapter.as_deref() {
            None => self.grid_size() == STANDARD_SIZE && !self.scripted && !self.disable_bombs,
            Some("f1e-adapter-r1") => self.supported_f1e(),
            Some("f2f3-probe-r1") => self.supported_f2f3_probe(),
            Some(_) => false,
        }
    }

    fn supported_f1e(&self) -> bool {
        // Exact code/name pairs from the KR 00967 script inventory. The marker
        // alone cannot admit a different map, grid or spawn count.
        let scripted8 = ((STANDARD_SIZE, true, false), 8);
        let scripted4 = ((STANDARD_SIZE, true, false), 4);
        let (expected, expected_spawns) = match (self.map_code, self.name.as_str()) {
            (1, "Aqua01")
            | (2, "Aqua02")
            | (3, "Aqua03")
            | (4, "Aqua04")
            | (5, "Aqua05")
            | (6, "Aqua06")
            | (7, "Aqua07")
            | (8, "Aqua08")
            | (9, "Aqua09")
            | (862, "NXCL_Aqua01")
            | (167, "CaJJ_Space02")
            | (168, "CaJJ_Space08")
            | (321, "Fm_Space01")
            | (322, "Fm_Space02")
            | (1113, "WL_Space08")
            | (871, "NXCL_PangLand15")
            | (885, "PangLand00")
            | (886, "PangLand02")
            | (887, "PangLand03")
            | (888, "PangLand04")
            | (889, "PangLand06")
            | (890, "PangLand07")
            | (891, "PangLand11")
            | (892, "PangLand12")
            | (893, "Pangland14")
            | (894, "PangLand15")
            | (895, "PangLand16") => scripted8,
            (301, "Fm_Coloring03") | (325, "Fm_Wriggle02") | (326, "Fm_Wriggle04") => scripted4,
            (code @ 171..=177, name) if name == format!("CaJJ_Wriggle{:02}", code - 170) => {
                scripted4
            }
            (code @ 318..=320, name) if name == format!("Fm_RescueET{:02}", code - 317) => {
                scripted4
            }
            (code @ 1063..=1070, name) if name == format!("Space{:02}", code - 1062) => scripted8,
            (81, "BSBigCamp08") | (82, "BSBigPatrit14") | (83, "BSBigVillage10") => {
                ((BIG_BATTLE_SIZE, false, false), 8)
            }
            (code @ 467..=476, name) if name == format!("LovelyRoom{:02}", code - 466) => {
                ((STANDARD_SIZE, true, true), 8)
            }
            (code @ 929..=934, name) if name == format!("RetroCampN{:02}", code - 928) => scripted8,
            (code @ 935..=940, name) if name == format!("RetroFactoryN{:02}", code - 934) => {
                scripted8
            }
            (code @ 941..=946, name) if name == format!("RetroForestN{:02}", code - 940) => {
                scripted8
            }
            (code @ 947..=952, name) if name == format!("RetroPatritN{:02}", code - 946) => {
                scripted8
            }
            (code @ 953..=958, name) if name == format!("RetroVillageN{:02}", code - 952) => {
                scripted8
            }
            (code @ 959..=963, name) if name == format!("RetroWriggleN{:02}", code - 958) => {
                scripted4
            }
            _ => return false,
        };
        (self.grid_size(), self.scripted, self.disable_bombs) == expected
            && self.spawns.len() == expected_spawns
            && self
                .spawns
                .iter()
                .collect::<std::collections::HashSet<_>>()
                .len()
                == expected_spawns
    }

    fn supported_f2f3_probe(&self) -> bool {
        // Exact profile metadata verified with the KR 00967 pack exporter.
        let (scripted, expected_spawns) = match (self.map_code, self.name.as_str()) {
            (910, "PopcadeB01") => (true, 2),
            (213, "Coloring01")
            | (301, "Fm_Coloring03")
            | (392, "Hdn_Wriggle02")
            | (393, "Hidden13")
            | (394, "Hidden14")
            | (395, "Hidden15")
            | (396, "Hidden19")
            | (397, "Hidden20")
            | (398, "Hidden21")
            | (501, "MonGolem01")
            | (536, "MonPen01")
            | (623, "MonSeal01")
            | (666, "MonSnowBear07")
            | (737, "MonTurtle01")
            | (915, "PopcadeC01")
            | (926, "RescueET01")
            | (1051, "SnowyFields07")
            | (1115, "Wriggle01")
            | (1146, "Zzolman01")
            | (302, "Fm_MonGolem01")
            | (303, "Fm_MonGolem02")
            | (304, "Fm_MonGolem03")
            | (314, "Fm_MonTurtle01")
            | (315, "Fm_MonTurtle02")
            | (316, "Fm_MonTurtle03")
            | (502, "MonGolem02")
            | (503, "MonGolem03")
            | (504, "MonGolem04")
            | (505, "MonGolem05")
            | (506, "MonGolem06")
            | (507, "MonGolem07")
            | (508, "MonGolem08")
            | (509, "MonGolem09")
            | (510, "MonGolem10")
            | (511, "MonGolem11")
            | (512, "MonGolem12")
            | (513, "MonGolem13")
            | (514, "MonGolem14")
            | (515, "MonGolem15")
            | (516, "MonGolem16")
            | (517, "MonGolem17")
            | (518, "MonGolem18")
            | (519, "MonGolem19")
            | (520, "MonGolem20")
            | (521, "MonGolem21")
            | (522, "MonGolem22")
            | (523, "MonGolem23")
            | (524, "MonGolem24")
            | (525, "MonGolem25")
            | (526, "MonGolem26")
            | (527, "MonGolem27")
            | (528, "MonNoviceGolem01")
            | (529, "MonNoviceGolem02")
            | (532, "MonNoviceTako01")
            | (533, "MonNoviceTako02")
            | (534, "MonNoviceTurtle01")
            | (535, "MonNoviceTurtle02")
            | (537, "MonPen02")
            | (538, "MonPen03")
            | (539, "MonPen04")
            | (540, "MonPen05")
            | (541, "MonPen06")
            | (542, "MonPen07")
            | (543, "MonPen08")
            | (544, "MonPen09")
            | (545, "MonPen10")
            | (546, "MonPen11")
            | (547, "MonPen12")
            | (548, "MonPen13")
            | (549, "MonPen14")
            | (550, "MonPen15")
            | (551, "MonPen16")
            | (552, "MonPen17")
            | (553, "MonPen18")
            | (554, "MonPen19")
            | (555, "MonPen20")
            | (556, "MonPen21")
            | (557, "MonPen22")
            | (558, "MonPen23")
            | (559, "MonPen24")
            | (560, "MonPen25")
            | (561, "MonPen26")
            | (562, "MonPen27")
            | (563, "MonPen28")
            | (564, "MonPen29")
            | (565, "MonPen30")
            | (566, "MonPen96")
            | (567, "MonPen97")
            | (568, "MonPen98")
            | (569, "MonPen99")
            | (570, "MonRobot01")
            | (571, "MonRobot02")
            | (572, "MonRobot03")
            | (573, "MonRobot04")
            | (574, "MonRobot05")
            | (575, "MonRobot06")
            | (576, "MonRobot07")
            | (577, "MonRobot08")
            | (578, "MonRobot09")
            | (579, "MonRobot10")
            | (580, "MonRobot11")
            | (581, "MonRobot12")
            | (582, "MonRobot13")
            | (583, "MonRobot14")
            | (584, "MonRobot15")
            | (585, "MonRobot16")
            | (586, "MonRobot17")
            | (587, "MonRobot18")
            | (624, "MonSeal02")
            | (625, "MonSeal03")
            | (626, "MonSeal04")
            | (627, "MonSeal05")
            | (628, "MonSeal06")
            | (629, "MonSeal07")
            | (630, "MonSeal08")
            | (631, "MonSeal09")
            | (632, "MonSeal10")
            | (633, "MonSeal11")
            | (634, "MonSeal12")
            | (635, "MonSeal13")
            | (636, "MonSeal14")
            | (637, "MonSeal15")
            | (638, "MonSeal16")
            | (639, "MonSeal17")
            | (640, "MonSeal18")
            | (641, "MonSeal19")
            | (642, "MonSeal20")
            | (643, "MonSeal21")
            | (644, "MonSeal22")
            | (645, "MonSeal23")
            | (646, "MonSeal24")
            | (647, "MonSeal25")
            | (648, "MonSeal26")
            | (649, "MonSeal27")
            | (650, "MonSeal28")
            | (651, "MonSeal29")
            | (652, "MonSeal30")
            | (656, "MonSeal96")
            | (657, "MonSeal97")
            | (658, "MonSeal98")
            | (659, "MonSeal99")
            | (682, "MonSnowBear23")
            | (691, "Monster01")
            | (692, "Monster02")
            | (693, "Monster03")
            | (694, "Monster04")
            | (695, "Monster05")
            | (696, "Monster06")
            | (697, "Monster07")
            | (698, "Monster08")
            | (699, "Monster09")
            | (700, "Monster10")
            | (701, "Monster11")
            | (702, "Monster12")
            | (703, "Monster13")
            | (704, "Monster14")
            | (705, "Monster15")
            | (706, "Monster16")
            | (707, "Monster17")
            | (708, "Monster18")
            | (709, "Monster19")
            | (710, "Monster20")
            | (711, "Monster21")
            | (712, "Monster22")
            | (713, "Monster23")
            | (714, "Monster24")
            | (715, "Monster25")
            | (716, "Monster26")
            | (717, "Monster27")
            | (718, "Monster28")
            | (719, "Monster29")
            | (720, "Monster30")
            | (721, "Monster31")
            | (722, "Monster32")
            | (723, "Monster33")
            | (724, "Monster34")
            | (725, "Monster35")
            | (726, "Monster36")
            | (727, "Monster37")
            | (728, "Monster38")
            | (729, "Monster39")
            | (730, "Monster40")
            | (731, "Monster41")
            | (732, "Monster42")
            | (733, "Monster96")
            | (734, "Monster97")
            | (735, "Monster98")
            | (736, "Monster99")
            | (738, "MonTurtle02")
            | (739, "MonTurtle03")
            | (740, "MonTurtle04")
            | (741, "MonTurtle05")
            | (742, "MonTurtle06")
            | (743, "MonTurtle07")
            | (744, "MonTurtle08")
            | (745, "MonTurtle09")
            | (746, "MonTurtle10")
            | (747, "MonTurtle11")
            | (748, "MonTurtle12")
            | (749, "MonTurtle13")
            | (750, "MonTurtle14")
            | (751, "MonTurtle15")
            | (752, "MonTurtle16")
            | (753, "MonTurtle17")
            | (754, "MonTurtle18")
            | (755, "MonTurtle19")
            | (756, "MonTurtle20")
            | (757, "MonTurtle21")
            | (758, "MonTurtle22")
            | (759, "MonTurtle23")
            | (760, "MonTurtle24")
            | (761, "MonTurtle25")
            | (762, "MonTurtle26")
            | (763, "MonTurtle27") => (true, 4),
            (21, "Baseball03")
            | (94, "CAhero01")
            | (204, "Clover01")
            | (344, "Gumiho01")
            | (355, "Hamster01")
            | (363, "Hdn_Alche_Aqua")
            | (368, "Hdn_Alche_Rab")
            | (373, "Hdn_Clover04")
            | (374, "Hdn_DarkCastle01")
            | (774, "MonWarsBBR")
            | (920, "Rabbit01")
            | (1045, "SnowyFields01")
            | (1083, "Tutorial01")
            | (1143, "Zombie04") => (true, 8),
            (192, "CAPong01")
            | (287, "Fm_AIBtlDesert05")
            | (372, "Hdn_Camp17")
            | (381, "Hdn_Patrit23")
            | (426, "Kart02") => (false, 4),
            (377, "Hdn_Mine01") | (386, "Hdn_R_Village10") | (391, "Hdn_Village09") => (false, 6),
            (87, "Bula00")
            | (288, "Fm_AIBtlForest24")
            | (289, "Fm_AIBtlPatrit14")
            | (290, "Fm_AIBtlTomb22")
            | (364, "Hdn_Alche_Cam")
            | (365, "Hdn_Alche_Ceme")
            | (366, "Hdn_Alche_Fac")
            | (369, "Hdn_Alice01")
            | (370, "Hdn_BlackLucy07")
            | (371, "Hdn_Caffe01")
            | (375, "Hdn_Factory22")
            | (376, "Hdn_Ice15")
            | (378, "Hdn_Mine02")
            | (379, "Hdn_Ocean25")
            | (380, "Hdn_Patrit20")
            | (382, "Hdn_R_Camp08")
            | (383, "Hdn_R_Factory07")
            | (384, "Hdn_R_Forest07")
            | (385, "Hdn_R_Patrit14")
            | (387, "Hdn_Smash01")
            | (388, "Hdn_Square01")
            | (390, "Hdn_Tomb02")
            | (399, "HiddenCatchTest00")
            | (1075, "SuperFighter16") => (false, 8),
            _ => return false,
        };
        self.grid_size() == STANDARD_SIZE
            && self.scripted == scripted
            && !self.disable_bombs
            && self.spawns.len() == expected_spawns
            && self
                .spawns
                .iter()
                .collect::<std::collections::HashSet<_>>()
                .len()
                == expected_spawns
    }

    pub(crate) fn load(pin: &FixturePin) -> io::Result<Self> {
        let mut value: Self = serde_json::from_slice(&pin.load()?).map_err(io::Error::other)?;
        if let Some(items) = &value.pack_items {
            crate::item_scope::apply_pack(&value.name, &mut value.drops, items)?;
        } else {
            crate::item_scope::apply(&value.name, &mut value.drops)?;
        }
        if !value.supported()
            || !(2..=8).contains(&value.spawns.len())
            || value
                .spawns
                .iter()
                .any(|[x, y]| *x >= value.width || *y >= value.height)
            || !(1..=64).contains(&value.name.len())
            || !value
                .name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_')
            || value.payload_sha256.len() != 64
            || !value.payload_sha256.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err(error());
        }
        Ok(value)
    }
    pub(crate) fn validate(
        &self,
        expected_count: usize,
        packets: &HashMap<String, Reply>,
        actors: &HashMap<PlayerId, ActorProfile>,
    ) -> io::Result<()> {
        if self.is_f1e() {
            // Standalone profiles have no choice-owned rule binding.
            return Err(error());
        }
        self.validate_selected(expected_count, packets, actors, 0, 1)
    }
    pub(crate) fn validate_selected(
        &self,
        expected_count: usize,
        packets: &HashMap<String, Reply>,
        actors: &HashMap<PlayerId, ActorProfile>,
        selected: usize,
        count: usize,
    ) -> io::Result<()> {
        let start = &packets["start"].payload;
        let wire::Start121Map {
            map_code: code,
            name,
            dynamic_index,
            ..
        } = wire::start121_map_context(start)?;
        let selection = packets["map"].payload.get(..8).ok_or_else(error)?;
        let (map_code, map_idx) = wire::map117_selection(selection)?;
        if code != self.map_code
            || name != self.name.as_bytes()
            || map_code != code
            || map_idx != dynamic_index
            || number(&packets["play"].payload[5..7], Width::U16)? != u64::from(code)
        {
            return Err(error());
        }
        // Native selects coordinates by this exported spawn ordinal; do not
        // replace pack coordinates with fixture coordinates from another map.
        let (start_stream, _) = stream(&start[1..])?;
        let rows = 43 + name.len();
        if usize::from(start_stream[rows - 5]) != expected_count {
            return Err(error());
        }
        if start_stream[rows..]
            .as_chunks::<26>()
            .0
            .iter()
            .any(|row| usize::from(row[2]) >= self.spawns.len())
        {
            return Err(error());
        }
        let (table, end) = stream(&packets["table"].payload)?;
        if end != packets["table"].payload.len() {
            return Err(error());
        }
        if table[5] == 0 {
            let inner = &table[6..];
            let rows = table_rows(inner)?;
            let has_group_headers = rows.iter().any(|r| r.code == u16::MAX);
            if has_group_headers {
                if rows.len() < count
                    || rows.get(dynamic_index as usize).is_none_or(|row| {
                        row.code != code
                            || (row.name != self.name.as_bytes()
                                && row.internal_name != self.name.as_bytes())
                            || row.id != dynamic_index
                    })
                    || rows.iter().enumerate().any(|(idx, row)| {
                        if row.code == u16::MAX {
                            row.id != idx as u32 || row.internal_name.is_empty()
                        } else if row.id as usize != idx {
                            rows.get(row.id as usize)
                                .is_none_or(|base| base.code != row.code)
                        } else {
                            false
                        }
                    })
                {
                    return Err(error());
                }
            } else if dynamic_index != selected as u32
                || rows.len() < count
                || rows.get(selected).is_none_or(|row| {
                    row.code != code
                        || (row.name != self.name.as_bytes()
                            && row.internal_name != self.name.as_bytes())
                        || row.id != selected as u32
                })
                || rows[count..].iter().any(|alias| {
                    rows.get(alias.id as usize)
                        .is_none_or(|base| base.code != alias.code)
                })
            {
                return Err(error());
            }
        } else if crate::sha256_hex(&table)
            != "9b30734b4feccf44fba7432f65137d7125f13e2580aea761749cca62543d98eb"
            || (code, self.name.as_str()) != (278, "ExVillage01")
            || selected != 0
            || count != 1
        {
            // Preserve the independently measured compressed baseline exactly.
            // New map tables use the already measured raw-selector0 schema;
            // no generic compressed decoder or inferred checksum is introduced.
            return Err(error());
        }
        let checksum = adler_zero(&table[5..]);
        for actor in actors.values() {
            let ready = &actor.packets["ready"].payload;
            let (_, end) = stream(ready)?;
            if ready.len() != end + 13
                || number(&ready[end..end + 4], Width::U32)? != u64::from(checksum)
            {
                return Err(error());
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(map_code: u16, name: &str, spawn_count: usize) -> Profile {
        Profile {
            name: name.to_owned(),
            map_code,
            width: STANDARD_SIZE.0,
            height: STANDARD_SIZE.1,
            spawns: (0..spawn_count).map(|x| [x as u8, 0]).collect(),
            scripted: true,
            payload_sha256: "0".repeat(64),
            adapter: Some("f2f3-probe-r1".to_owned()),
            disable_bombs: false,
            drops: Vec::new(),
            pack_items: None,
        }
    }

    #[test]
    fn f2f3_probe_allowlist_accepts_exact_profiles() {
        for (map_code, name, spawn_count) in [
            (21, "Baseball03", 8),
            (623, "MonSeal01", 4),
            (1051, "SnowyFields07", 4),
            (1143, "Zombie04", 8),
            (94, "CAhero01", 8),
            (926, "RescueET01", 4),
            (1045, "SnowyFields01", 8),
            (204, "Clover01", 8),
        ] {
            assert!(
                profile(map_code, name, spawn_count).supported(),
                "{map_code} {name}"
            );
        }
        let mut kart = profile(426, "Kart02", 4);
        kart.scripted = false;
        assert!(kart.supported(), "426 Kart02");
        let mut bula = profile(87, "Bula00", 8);
        bula.scripted = false;
        assert!(bula.supported(), "87 Bula00");
        assert!(profile(1083, "Tutorial01", 8).supported());
        assert!(profile(393, "Hidden13", 4).supported());
        let mut aibtl = profile(288, "Fm_AIBtlForest24", 8);
        aibtl.scripted = false;
        assert!(aibtl.supported());
        let mut hdn6 = profile(377, "Hdn_Mine01", 6);
        hdn6.scripted = false;
        assert!(hdn6.supported());
    }

    #[test]
    fn f2f3_probe_allowlist_rejects_unpinned_profiles() {
        let base = profile(623, "MonSeal01", 4);

        let mut unknown_adapter = base.clone();
        unknown_adapter.adapter = Some("unknown-adapter".to_owned());
        assert!(!unknown_adapter.supported());

        let mut missing_adapter = base.clone();
        missing_adapter.adapter = None;
        assert!(!missing_adapter.supported());

        let mut wrong_code = base.clone();
        wrong_code.map_code += 1;
        assert!(!wrong_code.supported());

        let mut wrong_spawn_count = base.clone();
        wrong_spawn_count.spawns.pop();
        assert!(!wrong_spawn_count.supported());

        let mut non_standard_grid = base.clone();
        non_standard_grid.width = BIG_BATTLE_SIZE.0;
        non_standard_grid.height = BIG_BATTLE_SIZE.1;
        assert!(!non_standard_grid.supported());

        let mut unlisted_scripted = base.clone();
        unlisted_scripted.map_code = 999;
        unlisted_scripted.name = "UnlistedScript".to_owned();
        assert!(!unlisted_scripted.supported());

        let mut not_scripted = base.clone();
        not_scripted.scripted = false;
        assert!(!not_scripted.supported());

        let mut bombs_disabled = base;
        bombs_disabled.disable_bombs = true;
        assert!(!bombs_disabled.supported());
    }

    #[test]
    fn default_and_f1e_adapter_paths_remain_unchanged() {
        let mut default_profile = profile(623, "MonSeal01", 4);
        default_profile.adapter = None;
        default_profile.scripted = false;
        assert!(default_profile.supported());

        let mut f1e_profile = profile(3, "Aqua03", 8);
        f1e_profile.adapter = Some("f1e-adapter-r1".to_owned());
        assert!(f1e_profile.supported());

        let mut f2f3_under_f1e = profile(623, "MonSeal01", 4);
        f2f3_under_f1e.adapter = Some("f1e-adapter-r1".to_owned());
        assert!(!f2f3_under_f1e.supported());
    }
}

struct TableRow<'a> {
    id: u32,
    b4: u8,
    gt1: u8,
    selectable: bool,
    code: u16,
    internal_name: &'a [u8],
    name: &'a [u8],
}
fn table_rows(inner: &[u8]) -> io::Result<Vec<TableRow<'_>>> {
    let count = u16::from_le_bytes(
        inner
            .get(..2)
            .ok_or_else(error)?
            .try_into()
            .expect("bounded"),
    ) as usize;
    if !(1..=2048).contains(&count) {
        return Err(error());
    }
    let mut at = 2;
    let mut rows = Vec::new();
    for _ in 0..count {
        let id = u32::from_le_bytes(
            inner
                .get(at..at + 4)
                .ok_or_else(error)?
                .try_into()
                .expect("bounded"),
        );
        let b4 = *inner.get(at + 4).ok_or_else(error)?;
        at += 5;
        let mut names = Vec::new();
        let mut gt1 = 0u8;
        let mut selectable = true;
        for group_idx in 0..2 {
            for _ in 0..2 {
                let n = u32::from_le_bytes(
                    inner
                        .get(at..at + 4)
                        .ok_or_else(error)?
                        .try_into()
                        .expect("bounded"),
                ) as usize;
                if n > 64 {
                    return Err(error());
                }
                let value = inner.get(at + 4..at + 4 + n).ok_or_else(error)?;
                names.push(value);
                at += 4 + n;
            }
            if group_idx == 0 {
                gt1 = *inner.get(at + 1).ok_or_else(error)?;
            } else {
                selectable = *inner.get(at + 1).ok_or_else(error)? != 0;
            }
            at += 2;
        }
        at += 7;
        let code = u16::from_le_bytes(
            inner
                .get(at..at + 2)
                .ok_or_else(error)?
                .try_into()
                .expect("bounded"),
        );
        at += 7;
        rows.push(TableRow {
            id,
            b4,
            gt1,
            selectable,
            code,
            internal_name: names[0],
            name: names[1],
        });
    }
    if at != inner.len() {
        return Err(error());
    }
    Ok(rows)
}
pub(crate) fn unselectable_table_rows(table_body: &[u8]) -> std::collections::HashSet<u32> {
    let Ok((table, end)) = stream(table_body) else {
        return std::collections::HashSet::new();
    };
    if end != table_body.len() || table.get(5) != Some(&0) {
        return std::collections::HashSet::new();
    }
    table_rows(&table[6..])
        .map(|rows| {
            rows.into_iter()
                .filter(|row| row.b4 == 0 && row.code != u16::MAX && !row.selectable)
                .map(|row| row.id)
                .collect()
        })
        .unwrap_or_default()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ChoiceConfig {
    pub map_profile: FixturePin,
    pub packets: HashMap<String, crate::LobbyPacketPin>,
    #[serde(default)]
    pub terrain: Option<crate::terrain::Config>,
    #[serde(default)]
    pub bomb_cancellation: Option<crate::rules::BombCancellationConfig>,
}
pub(crate) struct Choice {
    pub code: u16,
    pub index: u32,
    pub theme_gt1: u8,
    pub spawn_count: usize,
    pub spawns: Vec<[u8; 2]>,
    pub bodies: HashMap<crate::room_packets::Template, Vec<u8>>,
    pub floor: crate::pickups::Catalog,
    pub terrain: Option<crate::terrain::Terrain>,
    pub bomb_cancellation: Option<crate::rules::BombCancellationCells>,
}
pub(crate) struct Catalog {
    pub choices: Vec<Choice>,
    pub theme_headers: HashMap<u32, u8>,
}
impl Catalog {
    pub(crate) fn load(
        configs: &[ChoiceConfig],
        count: usize,
        root: &HashMap<String, Reply>,
        actors: &HashMap<PlayerId, ActorProfile>,
        needle: bool,
        item_policy: crate::pickups::Policy,
        managed_template: bool,
    ) -> io::Result<Self> {
        use crate::room_packets::Template;
        if !(2..=1024).contains(&configs.len()) {
            return Err(error());
        }
        let (theme_headers, theme_by_row) = match root.get("table") {
            Some(reply) => {
                let (table, end) = stream(&reply.payload)?;
                if end == reply.payload.len() && table.get(5) == Some(&0) {
                    let rows = table_rows(&table[6..])?;
                    let mut headers = HashMap::new();
                    let mut by_row = HashMap::new();
                    for row in rows {
                        if row.b4 != 0 {
                            continue;
                        }
                        if row.code == u16::MAX {
                            headers.insert(row.id, row.gt1);
                        } else {
                            by_row.insert(row.id, row.gt1);
                        }
                    }
                    (headers, by_row)
                } else {
                    (HashMap::new(), HashMap::new())
                }
            }
            None => (HashMap::new(), HashMap::new()),
        };
        let mut choices = Vec::new();
        let mut codes = std::collections::HashSet::new();
        for (index, cfg) in configs.iter().enumerate() {
            if cfg.terrain.is_some() && !item_policy.enabled() {
                return Err(io::Error::other("map terrain requires basic-item policy"));
            }
            if cfg.packets.len() != 4 {
                return Err(error());
            }
            let profile = Profile::load(&cfg.map_profile)?;
            let mut packets = root.clone();
            let mut bodies = HashMap::new();
            for (name, key) in [
                ("map", Template::Map117),
                ("start", Template::Start121),
                ("play", Template::Play196),
                ("floor", Template::Floor582),
            ] {
                let pin = cfg.packets.get(name).ok_or_else(error)?;
                let raw = pin.fixture.load()?;
                let frame = kr_wire::decode(&raw, pin.sequence.ok_or_else(error)?)
                    .map_err(io::Error::other)?;
                if pin.opcode != key.opcode()
                    || frame.opcode != key.opcode()
                    || !wire::header_matches(&raw[..37])
                {
                    return Err(error());
                }
                bodies.insert(key, frame.payload.clone());
                packets.insert(
                    name.into(),
                    Reply {
                        header: raw[..37].try_into().expect("decoded"),
                        opcode: frame.opcode,
                        payload: frame.payload,
                    },
                );
            }
            let template_count = if managed_template {
                count.min(profile.spawns.len())
            } else {
                count
            };
            profile.validate_selected(template_count, &packets, actors, index, configs.len())?;
            if !codes.insert(profile.map_code) {
                return Err(error());
            }
            let floor = crate::pickups::Catalog::from_floor_for_grid(
                &packets["floor"].payload,
                profile.grid_size(),
            )?;
            floor.validate_needle(needle)?;
            floor.validate_stat_policy(item_policy)?;
            let terrain = cfg
                .terrain
                .as_ref()
                .map(|terrain| {
                    terrain.validate_for_map(
                        &cfg.packets["map"].fixture.load()?,
                        &cfg.packets["start"].fixture.load()?,
                        &profile.payload_sha256,
                    )
                })
                .transpose()?;
            if terrain
                .as_ref()
                .is_some_and(|t| t.grid_size() != profile.grid_size())
                || (profile.is_f1e()
                    && terrain
                        .as_ref()
                        .is_none_or(|t| t.bombs_disabled() != profile.disable_bombs))
            {
                return Err(error());
            }
            let dynamic_index =
                wire::map117_selection(packets["map"].payload.get(..8).ok_or_else(error)?)?.1;
            choices.push(Choice {
                code: profile.map_code,
                index: dynamic_index,
                theme_gt1: theme_by_row.get(&dynamic_index).copied().unwrap_or(0),
                spawn_count: profile.spawns.len(),
                spawns: profile.spawns.clone(),
                bodies,
                floor,
                terrain,
                bomb_cancellation: cfg
                    .bomb_cancellation
                    .as_ref()
                    .map(|rule| match profile.grid_size() {
                        STANDARD_SIZE => rule.validate(&profile.payload_sha256),
                        grid => rule.validate_for_grid(&profile.payload_sha256, grid),
                    })
                    .transpose()?,
            });
        }
        for (name, key) in [
            ("map", Template::Map117),
            ("start", Template::Start121),
            ("play", Template::Play196),
            ("floor", Template::Floor582),
        ] {
            if root[name].payload != choices[0].bodies[&key] {
                return Err(error());
            }
        }
        Ok(Self {
            choices,
            theme_headers,
        })
    }
    pub(crate) fn theme_group_for_header(&self, index: u32) -> Option<u8> {
        self.theme_headers.get(&index).copied()
    }
    pub(crate) fn select(&self, code: u16, index: u32) -> io::Result<usize> {
        self.choices
            .iter()
            .position(|c| c.code == code && c.index == index)
            .or_else(|| self.choices.iter().position(|c| c.code == code))
            .ok_or_else(error)
    }
}
