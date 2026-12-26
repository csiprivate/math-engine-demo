// Masse des Gebiets und seiner Felder, wie in felder.rs. Steht fuer sich, damit auch
// Shader ohne Bilddaten damit rechnen.

const GEBIET = 65.536;
// Zellen von Boden, Feuchte und Hindernissen in m.
const BODEN_ZELLE = GEBIET / 2048.0;
// Zellen des Wassers in m.
const WASSER_ZELLE = GEBIET / 1024.0;
const WASSER_JE_M = 1024.0 / GEBIET;
// Zwischen diesen Entfernungen in m laufen Halme als Koerper aus, und der Boden malt das
// Gras.
const FERN_VON = 55.0;
const FERN_BIS = 85.0;

// --- Bereich, siehe bereich.rs. `ecke` zaehlt in Umzugsschritten.
const UMZUG = GEBIET / 16.0;
// Lage um den Nullpunkt.
const MITTIG = vec2i(-8);

// Weltzelle, die an diesem Platz eines Felds mit `n` Zellen je Kante liegt.
fn feld_zelle(platz: vec2u, n: u32, ecke: vec2i) -> vec2i {
    let ab = (ecke - MITTIG) * i32(n / 16u);
    return ab + ((vec2i(platz) - ab) & vec2i(i32(n) - 1));
}
fn ort_im_bereich(platz: vec2u, n: u32, ecke: vec2i) -> vec2f {
    return ((vec2f(feld_zelle(platz, n, ecke)) + 0.5) / f32(n) - 0.5) * GEBIET;
}
fn im_bereich(xz: vec2f, ecke: vec2i) -> bool {
    // Zwei Zellen vor dem Rand ist Schluss, dahinter liegt die Naht. Wie in bereich.rs.
    return all(abs(xz - vec2f(ecke - MITTIG) * UMZUG) < vec2f(GEBIET * 0.5 - 2.0 * BODEN_ZELLE));
}
// Abstand zum Rand in m, innen ueber 0.
fn bis_rand(xz: vec2f, ecke: vec2i) -> f32 {
    let p = abs(xz - vec2f(ecke - MITTIG) * UMZUG);
    return 0.5 * GEBIET - max(p.x, p.y);
}

