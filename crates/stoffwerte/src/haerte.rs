//! Ritzhärte nach Mohs, 1 Talk bis 10 Diamant.
//!
//! Sie entscheidet, welcher Stoff den anderen ritzt und wer beim Schlagen Späne
//! gibt. Alle Werte sind geschätzt, keiner ist mit einer Quelle belegt.

use crate::{StoffId, Wert, wert::ca};

/// `None`, wo Ritzhärte nichts sagt: lose, weiche und faserige Stoffe.
#[must_use]
pub fn mohs(id: StoffId) -> Option<Wert> {
    Some(match id {
        StoffId::Jaspis | StoffId::Feuerstein | StoffId::Quarz => ca(7.0, 6.5, 7.0),
        StoffId::Granit | StoffId::Porzellan => ca(6.5, 6.0, 7.0),
        StoffId::Pyrit => ca(6.2, 6.0, 6.5),
        // Die Quarzkörner sind härter, das Bindemittel gibt früher nach.
        StoffId::Sandstein => ca(6.2, 5.0, 7.0),
        StoffId::Basalt | StoffId::BasaltBlasig | StoffId::Steinzeug => ca(6.0, 5.0, 7.0),
        StoffId::Stricklava | StoffId::Flaschenglas => ca(5.5, 5.0, 6.0),
        StoffId::Gruenstein => ca(5.0, 4.0, 6.0),
        StoffId::Schiefer => ca(3.5, 3.0, 5.0),
        StoffId::Kalkstein => ca(3.0, 3.0, 4.0),
        StoffId::Schmiedeeisen | StoffId::Gusseisen => ca(4.5, 4.0, 5.5),
        StoffId::Korallenkalk | StoffId::Strandkalk | StoffId::Riffgestein => ca(3.5, 3.0, 4.0),
        StoffId::Korallenskelett | StoffId::Muschelschale => ca(3.5, 3.0, 4.0),
        StoffId::Kupfer | StoffId::Bronze => ca(3.0, 2.5, 3.5),
        _ => return None,
    })
}
