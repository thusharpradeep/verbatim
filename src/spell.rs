//! American to British spelling, with -ise. Only spelling: words a person said are never swapped
//! for other words, and spellings that depend on the meaning (check, practice, program) are left.
const PAIRS: &str = "color colour|colors colours|colored coloured|coloring colouring|colorful colourful|favor favour|favors favours|favored favoured|favorite favourite|favorites favourites|favorable favourable|behavior behaviour|behaviors behaviours|neighbor neighbour|neighbors neighbours|neighborhood neighbourhood|neighborhoods neighbourhoods|neighboring neighbouring|honor honour|honors honours|honored honoured|honorable honourable|labor labour|labored laboured|harbor harbour|rumor rumour|rumors rumours|humor humour|armor armour|armored armoured|vapor vapour|odor odour|odors odours|parlor parlour|savior saviour|endeavor endeavour|flavor flavour|flavors flavours|flavored flavoured|tumor tumour|tumors tumours|candor candour|rigor rigour|vigor vigour|splendor splendour|center centre|centers centres|centered centred|theater theatre|theaters theatres|kilometer kilometre|kilometers kilometres|centimeter centimetre|centimeters centimetres|millimeter millimetre|millimeters millimetres|liter litre|liters litres|caliber calibre|fiber fibre|somber sombre|specter spectre|defense defence|defenses defences|offense offence|offenses offences|pretense pretence|pretenses pretences|gray grey|grays greys|grayish greyish|traveled travelled|traveling travelling|traveler traveller|travelers travellers|canceled cancelled|canceling cancelling|labeled labelled|labeling labelling|modeled modelled|modeling modelling|counselor counsellor|counselors counsellors|counseling counselling|counseled counselled|signaled signalled|signaling signalling|fueled fuelled|fueling fuelling|quarreled quarrelled|quarreling quarrelling|leveled levelled|leveling levelling|paneled panelled|totaled totalled|totaling totalling|dialed dialled|dialing dialling|jewelry jewellery|jeweler jeweller|marvelous marvellous|woolen woollen|enroll enrol|enrollment enrolment|fulfill fulfil|fulfills fulfils|fulfillment fulfilment|installment instalment|installments instalments|skillful skilful|willful wilful|willfully wilfully|aluminum aluminium|pajamas pyjamas|mustache moustache|mustaches moustaches|plow plough|plowed ploughed|skeptical sceptical|skeptic sceptic|cozy cosy|artifact artefact|artifacts artefacts|maneuver manoeuvre|maneuvers manoeuvres|maneuvered manoeuvred|pediatric paediatric|pediatrician paediatrician|anesthetic anaesthetic|anesthesia anaesthesia|hemorrhage haemorrhage|diarrhea diarrhoea|estrogen oestrogen|encyclopedia encyclopaedia|analyze analyse|analyzed analysed|analyzes analyses|analyzing analysing|paralyze paralyse|paralyzed paralysed|paralyzing paralysing|catalog catalogue|dialog dialogue|judgment judgement|judgments judgements|acknowledgment acknowledgement|aging ageing|sulfur sulphur|molester molester|ax axe|cuz 'cause";
/// Words in -ize that are not the verb ending.
const KEEP: &[&str] = &["size", "sizes", "sized", "sizing", "prize", "prizes", "prized", "seize", "seizes", "seized", "seizing", "capsize", "capsized", "capsizes", "capsizing", "maize", "downsize", "downsized", "downsizing", "resize", "resized", "resizing", "oversize", "oversized", "bitesize", "undersized", "supersize", "supersized", "midsize", "midsized", "assize", "assizes", "apprize"];

/// The British form of one word, if it differs. Capitals and punctuation stay.
pub fn uk(t: &str) -> Option<String> {
    let a = t.find(char::is_alphabetic)?;
    let b = a + t[a..].rfind(char::is_alphabetic).map(|i| i + t[a + i..].chars().next().unwrap().len_utf8())?;
    let (core, tail) = match t[a..b].find(['\'', '\u{2019}']) {
        Some(i) if i > 0 => (&t[a..a + i], &t[a + i..]),
        _ => (&t[a..b], &t[b..]),
    };
    if core.contains('-') {
        let parts: Vec<String> = core.split('-').map(|p| uk(p).unwrap_or(p.into())).collect();
        let j = parts.join("-");
        return (j != core).then(|| format!("{}{j}{tail}", &t[..a]));
    }
    if !core.is_ascii() {
        return None;
    }
    let low = core.to_ascii_lowercase();
    let new = PAIRS.split('|').filter_map(|p| p.split_once(' ')).find(|p| p.0 == low && p.0 != p.1 && p.0 != "cuz").map(|p| p.1.to_string()).or_else(|| {
        if KEEP.contains(&low.as_str()) || low.len() < 6 {
            return None;
        }
        ["ization", "izations", "izational", "ize", "izes", "ized", "izing", "izer", "izers"].iter().find(|e| low.ends_with(*e)).map(|e| {
            let i = low.len() - e.len();
            format!("{}is{}", &low[..i], &low[i + 2..])
        })
    })?;
    let new = if core.len() > 1 && core.bytes().all(|c| c.is_ascii_uppercase()) { new.to_uppercase() } else if core.as_bytes()[0].is_ascii_uppercase() { new[..1].to_uppercase() + &new[1..] } else { new };
    Some(format!("{}{new}{tail}", &t[..a]))
}

/// A capital in the middle of a sentence is a name ("Rockefeller Center"), which keeps its spelling.
pub fn words<'a>(w: impl Iterator<Item = &'a mut String>) -> Vec<(String, String)> {
    let mut done = vec![];
    let mut start = true;
    for t in w {
        let name = t.chars().find(|c| c.is_alphabetic()).is_some_and(char::is_uppercase) && !start;
        start = crate::assign::ends_sentence(t);
        if let Some(n) = uk(t).filter(|_| !name) {
            done.push((t.clone(), n.clone()));
            *t = n;
        }
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn british() {
        for (a, b) in [("realize", "realise"), ("Realized,", "Realised,"), ("organizations.", "organisations."), ("color", "colour"), ("gray-colored", "grey-coloured"), ("neighbor's", "neighbour's"), ("DEFENSE", "DEFENCE"), ("(analyzing)", "(analysing)"), ("judgment", "judgement"), ("apologize", "apologise")] {
            assert_eq!(uk(a).as_deref(), Some(b));
        }
        for a in ["size", "seized", "prize", "capsized", "check", "program", "mom", "I", "50", "—", "colour", "horizon", "citizen", "molester", "cuz", "Elizabeth"] {
            assert_eq!(uk(a), None, "{a}");
        }
        let mut v: Vec<String> = "Center it. The Tim Center has color.".split(' ').map(String::from).collect();
        assert_eq!(words(v.iter_mut()).len(), 2);
        assert_eq!(v.join(" "), "Centre it. The Tim Center has colour.");
    }
}
