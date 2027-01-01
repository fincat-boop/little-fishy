//! The published TranslateGemma file is packed for Ollama's own runtime: it holds an image part, and lacks
//! some keys that llama.cpp requires. This writes a text-only copy that llama.cpp loads. The weights are
//! copied byte for byte, so the same input always gives the same output.
use std::io::{BufReader, Error, ErrorKind, Read, Result, Seek, SeekFrom, Write};

/// No key, name or list in a real file comes near this. A broken one must not fill the memory.
const MOST: u64 = 64 << 20;

fn bad(what: &str) -> Error {
    Error::new(ErrorKind::InvalidData, what)
}

/// Reads and remembers the raw bytes of what it read.
struct Header<R> {
    from: R,
    at: u64,
    seen: Vec<u8>,
}
impl<R: Read> Header<R> {
    fn take(&mut self, n: u64) -> Result<&[u8]> {
        if n > MOST {
            return Err(bad("a length is out of range"));
        }
        let start = self.seen.len();
        self.seen.resize(start + n as usize, 0);
        self.from.read_exact(&mut self.seen[start..])?;
        self.at += n;
        Ok(&self.seen[start..])
    }
    fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn u64(&mut self) -> Result<u64> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
    fn text(&mut self) -> Result<String> {
        let n = self.u64()?;
        String::from_utf8(self.take(n)?.to_vec()).map_err(|_| bad("a name is not text"))
    }
    fn value(&mut self, kind: u32) -> Result<()> {
        let size = |k| Some(match k { 0 | 1 | 7 => 1, 2 | 3 => 2, 4..=6 => 4, 10..=12 => 8, _ => return None });
        match kind {
            8 => drop(self.text()?),
            9 => {
                let (k, n) = (self.u32()?, self.u64()?);
                match size(k) {
                    Some(s) => drop(self.take(n.checked_mul(s).ok_or_else(|| bad("a list is too long"))?)?),
                    None if k == 8 => (0..n).try_for_each(|_| self.text().map(drop))?,
                    None => return Err(bad("an unknown kind of list")),
                }
            }
            k => drop(self.take(size(k).ok_or_else(|| bad("an unknown kind of value"))?)?),
        }
        Ok(())
    }
}

struct Tensor {
    name: String,
    /// The dimensions and the kind, as they were.
    shape: Vec<u8>,
    at: u64,
}

/// `on_bytes` hears how much was written so far, and stops the work by answering `false`.
pub fn text_only(from: impl Read + Seek, to: &mut impl Write, on_bytes: &mut dyn FnMut(u64) -> bool) -> Result<()> {
    let mut h = Header { from: BufReader::new(from), at: 0, seen: vec![] };
    if h.take(4)? != b"GGUF" {
        return Err(bad("not a GGUF file"));
    }
    let (version, tensors, keys) = (h.u32()?, h.u64()?, h.u64()?);
    let mut meta: Vec<(String, Vec<u8>)> = vec![];
    let mut align = 32u64;
    for _ in 0..keys {
        let key = h.text()?;
        h.seen.clear();
        let kind = h.u32()?;
        h.value(kind)?;
        let raw = std::mem::take(&mut h.seen);
        if key == "general.alignment" && kind == 4 {
            align = u32::from_le_bytes(raw[4..8].try_into().unwrap()).max(1) as u64;
        }
        if !key.starts_with("gemma3.vision.") && !key.starts_with("gemma3.mm.") {
            meta.push((key, raw));
        }
    }
    let mut all = vec![];
    for _ in 0..tensors {
        let name = h.text()?;
        h.seen.clear();
        let dims = h.u32()?;
        h.take(dims as u64 * 8)?;
        h.u32()?;
        let shape = std::mem::take(&mut h.seen);
        let at = h.u64()?;
        h.seen.clear();
        all.push(Tensor { name, shape, at });
    }
    let data = h.at.next_multiple_of(align);
    let mut file = h.from;
    let whole = file.seek(SeekFrom::End(0))?;
    let end = whole.checked_sub(data).ok_or_else(|| bad("the file is cut"))?;

    if all.iter().any(|t| t.at >= end) {
        return Err(bad("the file is cut"));
    }

    let mut add = |key: &str, kind: u32, value: &[u8]| {
        if !meta.iter().any(|(k, _)| k == key) {
            meta.push((key.into(), [&kind.to_le_bytes(), value].concat()));
        }
    };
    // Fixed properties of the Gemma 3 4B architecture, as llama.cpp's own converter writes them.
    add("gemma3.attention.layer_norm_rms_epsilon", 6, &1e-6f32.to_le_bytes());
    add("gemma3.rope.freq_base", 6, &1_000_000f32.to_le_bytes());
    add("gemma3.rope.freq_base_swa", 6, &10_000f32.to_le_bytes());
    if !meta.iter().any(|(k, _)| k.starts_with("gemma3.rope.scaling.")) {
        meta.push(("gemma3.rope.scaling.type".into(), [&8u32.to_le_bytes()[..], &6u64.to_le_bytes(), b"linear"].concat()));
        meta.push(("gemma3.rope.scaling.factor".into(), [6u32.to_le_bytes(), 8f32.to_le_bytes()].concat()));
    }

    let mut ends: Vec<u64> = all.iter().map(|t| t.at).chain([end]).collect();
    ends.sort_unstable();
    let size = |t: &Tensor| ends.iter().find(|e| **e > t.at).map_or(0, |e| e - t.at);
    let keep: Vec<&Tensor> = all.iter().filter(|t| !t.name.starts_with("v.") && !t.name.starts_with("mm.")).collect();

    let mut head = b"GGUF".to_vec();
    let name = |head: &mut Vec<u8>, s: &str| {
        head.extend((s.len() as u64).to_le_bytes());
        head.extend(s.as_bytes());
    };
    head.extend(version.to_le_bytes());
    head.extend((keep.len() as u64).to_le_bytes());
    head.extend((meta.len() as u64).to_le_bytes());
    for (k, raw) in &meta {
        name(&mut head, k);
        head.extend(raw);
    }
    let mut at = 0u64;
    for t in &keep {
        name(&mut head, &t.name);
        head.extend(&t.shape);
        head.extend(at.to_le_bytes());
        at += size(t).next_multiple_of(align);
    }
    head.resize(head.len().next_multiple_of(align as usize), 0);
    to.write_all(&head)?;

    let (mut done, mut buf) = (head.len() as u64, vec![0u8; 1 << 20]);
    for t in keep {
        let mut left = size(t);
        let pad = left.next_multiple_of(align) - left;
        file.seek(SeekFrom::Start(data + t.at))?;
        while left > 0 {
            let n = left.min(buf.len() as u64) as usize;
            file.read_exact(&mut buf[..n])?;
            to.write_all(&buf[..n])?;
            left -= n as u64;
            done += n as u64;
            if !on_bytes(done) {
                return Err(ErrorKind::Interrupted.into());
            }
        }
        to.write_all(&vec![0; pad as usize])?;
        done += pad;
    }
    to.flush()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::Cursor;

    /// A tiny file with two text tensors and one image tensor between them.
    pub(crate) fn sample() -> Vec<u8> {
        let s = |t: &str| [&(t.len() as u64).to_le_bytes()[..], t.as_bytes()].concat();
        let mut f = [&b"GGUF"[..], &3u32.to_le_bytes(), &3u64.to_le_bytes(), &4u64.to_le_bytes()].concat();
        f.extend([s("general.name"), 8u32.to_le_bytes().to_vec(), s("tiny")].concat());
        f.extend([s("gemma3.vision.size"), 4u32.to_le_bytes().to_vec(), 9u32.to_le_bytes().to_vec()].concat());
        f.extend([s("tokens"), 9u32.to_le_bytes().to_vec(), 8u32.to_le_bytes().to_vec(), 2u64.to_le_bytes().to_vec(), s("a"), s("שלום")].concat());
        f.extend([s("gemma3.rope.freq_base"), 6u32.to_le_bytes().to_vec(), 5f32.to_le_bytes().to_vec()].concat());
        for (name, at) in [("a.weight", 0u64), ("v.image", 32), ("b.weight", 64)] {
            f.extend([s(name), 1u32.to_le_bytes().to_vec(), 5u64.to_le_bytes().to_vec(), 0u32.to_le_bytes().to_vec(), at.to_le_bytes().to_vec()].concat());
        }
        f.resize(f.len().next_multiple_of(32), 0);
        for fill in [1u8, 2, 3] {
            f.extend([fill; 20]);
            f.extend([0; 12]);
        }
        f
    }

    #[test]
    fn keeps_the_text_and_drops_the_pictures() {
        let mut out = vec![];
        text_only(Cursor::new(sample()), &mut out, &mut |_| true).unwrap();
        let has = |t: &str| out.windows(t.len()).any(|w| w == t.as_bytes());
        assert!(has("a.weight") && has("b.weight") && has("שלום") && has("gemma3.rope.scaling.type"));
        assert!(!has("v.image") && !has("gemma3.vision.size"));
        assert_eq!(out.windows(21).filter(|w| w == b"gemma3.rope.freq_base").count(), 2, "its own, and the swa one that was missing");
        assert_eq!((out.len() % 32, &out[out.len() - 64..out.len() - 44], &out[out.len() - 32..out.len() - 12]), (0, &[1u8; 20][..], &[3u8; 20][..]));
        let mut again = vec![];
        text_only(Cursor::new(out.clone()), &mut again, &mut |_| true).unwrap();
        assert_eq!(again, out, "a text-only file stays as it is");
    }

    #[test]
    fn broken_files_and_stopping() {
        let run = |f: Vec<u8>, go: bool| text_only(Cursor::new(f), &mut vec![], &mut |_| go);
        assert!(run(b"<html>".to_vec(), true).is_err());
        for cut in [3, 40, 150, 330] {
            assert!(run(sample()[..cut].to_vec(), true).is_err(), "{cut}");
        }
        let mut huge = sample();
        huge[24..32].copy_from_slice(&u64::MAX.to_le_bytes());
        assert!(run(huge, true).is_err());
        assert_eq!(run(sample(), false).unwrap_err().kind(), ErrorKind::Interrupted);
    }

    /// PANEL_OLLAMA is the published file. Compares the outcome with the hash in `model.rs`.
    #[test]
    #[ignore]
    fn the_real_file() {
        use sha2::{Digest, Sha256};
        struct Hash(Sha256);
        impl Write for Hash {
            fn write(&mut self, b: &[u8]) -> Result<usize> {
                self.0.update(b);
                Ok(b.len())
            }
            fn flush(&mut self) -> Result<()> {
                Ok(())
            }
        }
        let (mut h, mut size) = (Hash(Sha256::new()), 0);
        let f = std::fs::File::open(std::env::var("PANEL_OLLAMA").unwrap()).unwrap();
        text_only(f, &mut h, &mut |n| { size = n; true }).unwrap();
        assert_eq!((crate::model::hex(h.0), size), (crate::model::GEMMA.text_sha256.into(), crate::model::GEMMA.text_size));
    }
}
