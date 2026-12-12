//! The AVM2 bytecode of a Scaleform movie (the body of a `DoABC` tag): enough
//! to give the movie more classes made like one of its own.
//!
//! Welcome to Vice: the title's icon movie defines one small class for each
//! icon (`Main_Button_<n>`, a `SpriteAsset` with an empty constructor and
//! its own script). [`with_copies`] adds classes made like one of them under
//! new names, so that new icon sprites can be exported under those names.
//! Only what such a class is made of is read and written: a class with
//! traits, method options or exceptions of its own is refused.

use std::collections::HashMap;
use std::ops::Range;

/// Kinds of constant pool names this module copies: a qualified name (a
/// namespace and a name) and a multiname (a name and a namespace set),
/// each also as an attribute.
const QNAME: [u8; 2] = [0x07, 0x0D];
const MULTINAME: [u8; 2] = [0x09, 0x0E];

/// Trait kinds and the flag that adds metadata.
const TRAIT_CLASS: u8 = 4;
const TRAIT_METADATA: u8 = 0x40;
/// Instance flags: a protected namespace follows.
const CLASS_PROTECTED_NS: u8 = 8;
/// Method flags: optional parameters and parameter names follow.
const METHOD_HAS_OPTIONAL: u8 = 0x08;
const METHOD_HAS_PARAM_NAMES: u8 = 0x80;

/// Opcodes of the code this module copies, and their operands.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Operand {
    None,
    /// A name of the constant pool.
    Name,
    /// A class index.
    Class,
    /// Another `u30` (an argument count).
    Count,
}

fn operand(opcode: u8) -> Option<Operand> {
    Some(match opcode {
        // getlocal0, pushscope, popscope, returnvoid, returnvalue
        0xD0 | 0x30 | 0x1D | 0x47 | 0x48 => Operand::None,
        // findpropstrict, getlex, initproperty, findproperty, getproperty
        0x5D | 0x60 | 0x68 | 0x5E | 0x66 => Operand::Name,
        0x58 => Operand::Class,
        // constructsuper
        0x49 => Operand::Count,
        _ => return None,
    })
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn u8(&mut self) -> Option<u8> {
        let byte = *self.bytes.get(self.at)?;
        self.at += 1;
        Some(byte)
    }

    fn u30(&mut self) -> Option<u32> {
        let mut value = 0u32;
        for shift in (0..35).step_by(7) {
            let byte = self.u8()?;
            value |= u32::from(byte & 0x7F) << shift;
            if byte & 0x80 == 0 {
                return Some(value);
            }
        }
        None
    }

    fn skip(&mut self, count: usize) -> Option<()> {
        self.at = self.at.checked_add(count).filter(|&end| end <= self.bytes.len())?;
        Some(())
    }

    fn count(&mut self) -> Option<usize> {
        usize::try_from(self.u30()?).ok()
    }

    /// A constant pool table's entry count (the count less the implied 0th).
    fn pool_count(&mut self) -> Option<usize> {
        Some(self.count()?.saturating_sub(1))
    }
}

fn put_u30(out: &mut Vec<u8>, mut value: u32) {
    loop {
        let byte = (value & 0x7F) as u8;
        value >>= 7;
        if value == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}

fn index(value: usize) -> Option<u32> {
    u32::try_from(value).ok()
}

/// A table read: its entries' ranges in the bytes.
struct Table {
    /// The count's own bytes.
    count: Range<usize>,
    entries: Vec<Range<usize>>,
}

/// A name of the constant pool: its kind, and its name string and namespace
/// (or namespace set) when it is a kind this module copies.
#[derive(Clone, Copy)]
struct Name {
    kind: u8,
    string: u32,
    space: u32,
}

/// One instance (with its class's static half) as read.
struct Instance {
    name: u32,
    super_name: u32,
    flags: u8,
    protected: Option<u32>,
    interfaces: Vec<u32>,
    init: u32,
    traits_empty: bool,
}

struct Body {
    method: u32,
    stack: [u32; 4],
    code: Range<usize>,
    plain: bool,
}

struct Script {
    init: u32,
    /// Its one class trait: name, kind byte, slot and class index.
    class: Option<(u32, u8, u32, u32)>,
}

struct File {
    strings: Table,
    string_text: Vec<Range<usize>>,
    namespaces: Table,
    spaces: Vec<(u8, u32)>,
    multinames: Table,
    names: Vec<Name>,
    methods: Table,
    metadata: Range<usize>,
    class_count: Range<usize>,
    instances: Vec<Range<usize>>,
    instance: Vec<Instance>,
    classes: Vec<Range<usize>>,
    class_init: Vec<(u32, bool)>,
    scripts: Table,
    script: Vec<Script>,
    bodies: Table,
    body: Vec<Body>,
    /// Where each part starts and ends, in order (the parts between them
    /// are copied as they are).
    ints_to_strings: Range<usize>,
    nssets: Range<usize>,
}

fn traits(r: &mut Reader) -> Option<Vec<(u32, u8, u32, u32)>> {
    let mut found = Vec::new();
    for _ in 0..r.count()? {
        let name = r.u30()?;
        let kind = r.u8()?;
        let (a, b) = match kind & 0x0F {
            0 | 6 => {
                let slot = r.u30()?;
                let _type = r.u30()?;
                let value = r.u30()?;
                if value != 0 {
                    r.u8()?;
                }
                (slot, 0)
            }
            TRAIT_CLASS | 1 | 2 | 3 | 5 => (r.u30()?, r.u30()?),
            _ => return None,
        };
        if kind & TRAIT_METADATA != 0 {
            for _ in 0..r.count()? {
                r.u30()?;
            }
        }
        found.push((name, kind, a, b));
    }
    Some(found)
}

fn read(bytes: &[u8]) -> Option<File> {
    let mut r = Reader { bytes, at: 4 };
    let pool_start = r.at;
    for _ in 0..r.pool_count()? {
        r.u30()?;
    }
    for _ in 0..r.pool_count()? {
        r.u30()?;
    }
    let doubles = r.pool_count()?;
    r.skip(doubles.checked_mul(8)?)?;
    let ints_to_strings = pool_start..r.at;

    let count_at = r.at;
    let n = r.pool_count()?;
    let count = count_at..r.at;
    let mut entries = Vec::with_capacity(n);
    let mut string_text = Vec::with_capacity(n);
    for _ in 0..n {
        let start = r.at;
        let len = r.count()?;
        let text = r.at;
        r.skip(len)?;
        entries.push(start..r.at);
        string_text.push(text..r.at);
    }
    let strings = Table { count, entries };

    let count_at = r.at;
    let n = r.pool_count()?;
    let count = count_at..r.at;
    let mut entries = Vec::with_capacity(n);
    let mut spaces = Vec::with_capacity(n);
    for _ in 0..n {
        let start = r.at;
        let kind = r.u8()?;
        let name = r.u30()?;
        entries.push(start..r.at);
        spaces.push((kind, name));
    }
    let namespaces = Table { count, entries };

    let nssets_start = r.at;
    for _ in 0..r.pool_count()? {
        for _ in 0..r.count()? {
            r.u30()?;
        }
    }
    let nssets = nssets_start..r.at;

    let count_at = r.at;
    let n = r.pool_count()?;
    let count = count_at..r.at;
    let mut entries = Vec::with_capacity(n);
    let mut names = Vec::with_capacity(n);
    for _ in 0..n {
        let start = r.at;
        let kind = r.u8()?;
        let name = match kind {
            k if QNAME.contains(&k) => {
                let space = r.u30()?;
                Name { kind, string: r.u30()?, space }
            }
            k if MULTINAME.contains(&k) => {
                let string = r.u30()?;
                Name { kind, string, space: r.u30()? }
            }
            0x0F | 0x10 => Name { kind, string: r.u30()?, space: 0 },
            0x11 | 0x12 => Name { kind, string: 0, space: 0 },
            0x1B | 0x1C => Name { kind, string: 0, space: r.u30()? },
            0x1D => {
                r.u30()?;
                for _ in 0..r.count()? {
                    r.u30()?;
                }
                Name { kind, string: 0, space: 0 }
            }
            _ => return None,
        };
        entries.push(start..r.at);
        names.push(name);
    }
    let multinames = Table { count, entries };

    let count_at = r.at;
    let n = r.count()?;
    let count = count_at..r.at;
    let mut entries = Vec::with_capacity(n);
    for _ in 0..n {
        let start = r.at;
        let params = r.count()?;
        r.u30()?;
        for _ in 0..params {
            r.u30()?;
        }
        r.u30()?;
        let flags = r.u8()?;
        if flags & METHOD_HAS_OPTIONAL != 0 {
            for _ in 0..r.count()? {
                r.u30()?;
                r.u8()?;
            }
        }
        if flags & METHOD_HAS_PARAM_NAMES != 0 {
            for _ in 0..params {
                r.u30()?;
            }
        }
        entries.push(start..r.at);
    }
    let methods = Table { count, entries };

    let metadata_start = r.at;
    for _ in 0..r.count()? {
        r.u30()?;
        for _ in 0..r.count()? {
            r.u30()?;
            r.u30()?;
        }
    }
    let metadata = metadata_start..r.at;

    let count_at = r.at;
    let n = r.count()?;
    let class_count = count_at..r.at;
    let mut instances = Vec::with_capacity(n);
    let mut instance = Vec::with_capacity(n);
    for _ in 0..n {
        let start = r.at;
        let name = r.u30()?;
        let super_name = r.u30()?;
        let flags = r.u8()?;
        let protected = if flags & CLASS_PROTECTED_NS != 0 { Some(r.u30()?) } else { None };
        let interfaces = (0..r.count()?).map(|_| r.u30()).collect::<Option<Vec<_>>>()?;
        let init = r.u30()?;
        let traits_empty = traits(&mut r)?.is_empty();
        instances.push(start..r.at);
        instance.push(Instance { name, super_name, flags, protected, interfaces, init, traits_empty });
    }
    let mut classes = Vec::with_capacity(n);
    let mut class_init = Vec::with_capacity(n);
    for _ in 0..n {
        let start = r.at;
        let init = r.u30()?;
        let empty = traits(&mut r)?.is_empty();
        classes.push(start..r.at);
        class_init.push((init, empty));
    }

    let count_at = r.at;
    let n = r.count()?;
    let count = count_at..r.at;
    let mut entries = Vec::with_capacity(n);
    let mut script = Vec::with_capacity(n);
    for _ in 0..n {
        let start = r.at;
        let init = r.u30()?;
        let found = traits(&mut r)?;
        let class = match found.as_slice() {
            [(name, kind, slot, class)] if kind & 0x0F == TRAIT_CLASS && kind & TRAIT_METADATA == 0 => {
                Some((*name, *kind, *slot, *class))
            }
            _ => None,
        };
        entries.push(start..r.at);
        script.push(Script { init, class });
    }
    let scripts = Table { count, entries };

    let count_at = r.at;
    let n = r.count()?;
    let count = count_at..r.at;
    let mut entries = Vec::with_capacity(n);
    let mut body = Vec::with_capacity(n);
    for _ in 0..n {
        let start = r.at;
        let method = r.u30()?;
        let stack = [r.u30()?, r.u30()?, r.u30()?, r.u30()?];
        let len = r.count()?;
        let code = r.at..r.at.checked_add(len)?;
        r.skip(len)?;
        let exceptions = r.count()?;
        for _ in 0..exceptions {
            for _ in 0..5 {
                r.u30()?;
            }
        }
        let empty = traits(&mut r)?.is_empty();
        entries.push(start..r.at);
        body.push(Body { method, stack, code, plain: exceptions == 0 && empty });
    }
    let bodies = Table { count, entries };
    (r.at == bytes.len()).then_some(File {
        strings,
        string_text,
        namespaces,
        spaces,
        multinames,
        names,
        methods,
        metadata,
        class_count,
        instances,
        instance,
        classes,
        class_init,
        scripts,
        script,
        bodies,
        body,
        ints_to_strings,
        nssets,
    })
}

/// The code of `code` with each name operand in `names` and each class
/// operand equal to `class.0` changed. `None` on an opcode this module does
/// not know.
fn copied_code(code: &[u8], names: &HashMap<u32, u32>, class: (u32, u32)) -> Option<Vec<u8>> {
    let mut r = Reader { bytes: code, at: 0 };
    let mut out = Vec::with_capacity(code.len() + 4);
    while r.at < code.len() {
        let opcode = r.u8()?;
        out.push(opcode);
        match operand(opcode)? {
            Operand::None => {}
            Operand::Name => {
                let name = r.u30()?;
                put_u30(&mut out, names.get(&name).copied().unwrap_or(name));
            }
            Operand::Class => {
                let index = r.u30()?;
                put_u30(&mut out, if index == class.0 { class.1 } else { index });
            }
            Operand::Count => {
                let count = r.u30()?;
                put_u30(&mut out, count);
            }
        }
    }
    Some(out)
}

/// The body of a `DoABC` tag with, for each of `names`, a class made like
/// the class named `template` (the name without its package), under that
/// name in the same package. `None` when the body cannot be read, there is
/// no such class, or it is not one this module copies (see the module).
#[must_use]
pub fn with_copies(tag_body: &[u8], template: &str, names: &[String]) -> Option<Vec<u8>> {
    // Flags, then a NUL-ended name, then the file.
    let name_end = tag_body.get(4..)?.iter().position(|&b| b == 0)? + 5;
    let head = tag_body.get(..name_end)?;
    let bytes = tag_body.get(name_end..)?;
    let file = read(bytes)?;
    let text = |string: u32| -> Option<&[u8]> {
        bytes.get(file.string_text.get(usize::try_from(string).ok()?.checked_sub(1)?)?.clone())
    };
    let name_of = |name: u32| -> Option<Name> { file.names.get(usize::try_from(name).ok()?.checked_sub(1)?).copied() };
    let class = file.instance.iter().position(|instance| {
        name_of(instance.name).is_some_and(|n| QNAME.contains(&n.kind) && text(n.string) == Some(template.as_bytes()))
    })?;
    let instance = &file.instance[class];
    let (class_init, class_empty) = file.class_init[class];
    if !instance.traits_empty || !class_empty {
        return None;
    }
    let script_at = file.script.iter().position(|s| s.class.is_some_and(|c| c.3 == index(class).unwrap_or(u32::MAX)))?;
    let script = &file.script[script_at];
    let (_, trait_kind, slot, _) = script.class?;
    let body_of = |method: u32| file.body.iter().find(|b| b.method == method && b.plain);
    let bodies = [body_of(instance.init)?, body_of(class_init)?, body_of(script.init)?];
    let method_entry = |method: u32| file.methods.entries.get(usize::try_from(method).ok()?).cloned();
    // The template's own names: those whose string is the class's name.
    let template_string = name_of(instance.name)?.string;
    let own_names: Vec<u32> = (1..=index(file.names.len())?)
        .filter(|&n| name_of(n).is_some_and(|x| (QNAME.contains(&x.kind) || MULTINAME.contains(&x.kind)) && x.string == template_string))
        .collect();
    let protected_space = instance.protected.and_then(|ns| Some((ns, *file.spaces.get(usize::try_from(ns).ok()?.checked_sub(1)?)?)));
    let protected_text = protected_space.and_then(|(_, (_, s))| text(s)).map(<[u8]>::to_vec);

    let strings_now = index(file.strings.entries.len() + 1)?;
    let spaces_now = index(file.namespaces.entries.len() + 1)?;
    let names_now = index(file.names.len() + 1)?;
    let methods_now = index(file.methods.entries.len())?;
    let classes_now = index(file.instance.len())?;

    let mut new_strings: Vec<Vec<u8>> = Vec::new();
    let mut new_spaces: Vec<(u8, u32)> = Vec::new();
    let mut new_names: Vec<Name> = Vec::new();
    let mut new_methods: Vec<Range<usize>> = Vec::new();
    let mut new_instances: Vec<Vec<u8>> = Vec::new();
    let mut new_classes: Vec<Vec<u8>> = Vec::new();
    let mut new_scripts: Vec<Vec<u8>> = Vec::new();
    let mut new_bodies: Vec<Vec<u8>> = Vec::new();
    for (k, name) in names.iter().enumerate() {
        let string = strings_now + index(new_strings.len())?;
        new_strings.push(name.as_bytes().to_vec());
        // Each of the template's names, again with the new string.
        let mut renamed = HashMap::new();
        for &own in &own_names {
            let mut copy = name_of(own)?;
            copy.string = string;
            renamed.insert(own, names_now + index(new_names.len())?);
            new_names.push(copy);
        }
        let class_name = *renamed.get(&instance.name)?;
        // The protected namespace, named after the class when the template's is.
        let protected = match (protected_space, &protected_text) {
            (Some((_, (kind, _))), Some(old)) if old.ends_with(template.as_bytes()) => {
                let mut renamed_text = old[..old.len() - template.len()].to_vec();
                renamed_text.extend(name.as_bytes());
                let s = strings_now + index(new_strings.len())?;
                new_strings.push(renamed_text);
                new_spaces.push((kind, s));
                Some(spaces_now + index(new_spaces.len() - 1)?)
            }
            (Some((ns, _)), _) => Some(ns),
            (None, _) => None,
        };
        let methods = [0u32, 1, 2].map(|m| methods_now + index(k * 3).unwrap_or(0) + m);
        for method in [instance.init, class_init, script.init] {
            new_methods.push(method_entry(method)?);
        }
        let this_class = classes_now + index(k)?;

        let mut entry = Vec::new();
        put_u30(&mut entry, class_name);
        put_u30(&mut entry, instance.super_name);
        entry.push(instance.flags);
        if let Some(ns) = protected {
            put_u30(&mut entry, ns);
        }
        put_u30(&mut entry, index(instance.interfaces.len())?);
        for &i in &instance.interfaces {
            put_u30(&mut entry, i);
        }
        put_u30(&mut entry, methods[0]);
        put_u30(&mut entry, 0);
        new_instances.push(entry);

        let mut entry = Vec::new();
        put_u30(&mut entry, methods[1]);
        put_u30(&mut entry, 0);
        new_classes.push(entry);

        let mut entry = Vec::new();
        put_u30(&mut entry, methods[2]);
        put_u30(&mut entry, 1);
        put_u30(&mut entry, class_name);
        entry.push(trait_kind);
        put_u30(&mut entry, slot);
        put_u30(&mut entry, this_class);
        new_scripts.push(entry);

        for (body, method) in bodies.iter().zip(methods) {
            let code = copied_code(bytes.get(body.code.clone())?, &renamed, (index(class)?, this_class))?;
            let mut entry = Vec::new();
            put_u30(&mut entry, method);
            for value in body.stack {
                put_u30(&mut entry, value);
            }
            put_u30(&mut entry, index(code.len())?);
            entry.extend(code);
            put_u30(&mut entry, 0);
            put_u30(&mut entry, 0);
            new_bodies.push(entry);
        }
    }

    let mut out = head.to_vec();
    out.extend(bytes.get(..4)?);
    out.extend(bytes.get(file.ints_to_strings.clone())?);
    let pool = |out: &mut Vec<u8>, table: &Table, added: usize| -> Option<()> {
        let total = table.entries.len() + added;
        put_u30(out, if total == 0 { 0 } else { index(total + 1)? });
        out.extend(bytes.get(table.entries.first().map_or(table.count.end, |e| e.start)..table.entries.last().map_or(table.count.end, |e| e.end))?);
        Some(())
    };
    let list = |out: &mut Vec<u8>, entries: &[Range<usize>], count: &Range<usize>, added: usize| -> Option<()> {
        put_u30(out, index(entries.len() + added)?);
        out.extend(bytes.get(entries.first().map_or(count.end, |e| e.start)..entries.last().map_or(count.end, |e| e.end))?);
        Some(())
    };
    pool(&mut out, &file.strings, new_strings.len())?;
    for s in &new_strings {
        put_u30(&mut out, index(s.len())?);
        out.extend(s);
    }
    pool(&mut out, &file.namespaces, new_spaces.len())?;
    for &(kind, s) in &new_spaces {
        out.push(kind);
        put_u30(&mut out, s);
    }
    out.extend(bytes.get(file.nssets.clone())?);
    pool(&mut out, &file.multinames, new_names.len())?;
    for n in &new_names {
        out.push(n.kind);
        if QNAME.contains(&n.kind) {
            put_u30(&mut out, n.space);
            put_u30(&mut out, n.string);
        } else {
            put_u30(&mut out, n.string);
            put_u30(&mut out, n.space);
        }
    }
    list(&mut out, &file.methods.entries, &file.methods.count, new_methods.len())?;
    for m in &new_methods {
        out.extend(bytes.get(m.clone())?);
    }
    out.extend(bytes.get(file.metadata.clone())?);
    put_u30(&mut out, index(file.instance.len() + names.len())?);
    out.extend(bytes.get(file.instances.first().map_or(file.class_count.end, |e| e.start)..file.instances.last().map_or(file.class_count.end, |e| e.end))?);
    for e in &new_instances {
        out.extend(e);
    }
    out.extend(bytes.get(file.classes.first().map_or(file.class_count.end, |e| e.start)..file.classes.last().map_or(file.class_count.end, |e| e.end))?);
    for e in &new_classes {
        out.extend(e);
    }
    list(&mut out, &file.scripts.entries, &file.scripts.count, new_scripts.len())?;
    for e in &new_scripts {
        out.extend(e);
    }
    list(&mut out, &file.bodies.entries, &file.bodies.count, new_bodies.len())?;
    for e in &new_bodies {
        out.extend(e);
    }
    let _ = script_at;
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tiny file: one class `pkg.Old` (a QName and a multiname of its own
    /// name), its constructor, static constructor and script.
    fn tiny() -> Vec<u8> {
        let mut f = vec![0x10, 0, 0x2E, 0];
        f.extend([0, 0, 0]); // ints, uints, doubles
        // strings: "", "pkg", "Old", "Base"
        f.push(4);
        for s in ["pkg", "Old", "Base"] {
            f.push(s.len() as u8);
            f.extend(s.as_bytes());
        }
        f.extend([2, 0x16, 1]); // one package namespace "pkg"
        f.extend([2, 1, 1]); // one ns set {1}
        // names: 1 QName(pkg, Old), 2 QName(pkg, Base), 3 Multiname(Old, set 1)
        f.extend([4, 0x07, 1, 2, 0x07, 1, 3, 0x09, 2, 1]);
        f.push(3); // methods
        for _ in 0..3 {
            f.extend([0, 0, 0, 0]);
        }
        f.push(0); // metadata
        f.push(1); // classes
        f.extend([1, 2, 1, 0, 0, 0]); // instance: Old : Base, sealed, no interfaces, init 0, no traits
        f.extend([1, 0]); // class: init 1, no traits
        f.extend([1, 2, 1, 1, 0x04, 0, 0]); // script: init 2, trait class Old slot 0 class 0
        f.push(3); // bodies
        f.extend([0, 1, 1, 9, 10, 6, 0xD0, 0x30, 0xD0, 0x49, 0, 0x47, 0, 0]);
        f.extend([1, 1, 1, 9, 10, 3, 0xD0, 0x30, 0x47, 0, 0]);
        f.extend([2, 2, 1, 1, 9, 11, 0xD0, 0x30, 0x5D, 3, 0x60, 2, 0x58, 0, 0x68, 1, 0x47, 0, 0]);
        let mut body = vec![1, 0, 0, 0, b'x', 0];
        body.extend(f);
        body
    }

    #[test]
    fn a_class_is_copied_under_new_names() {
        let old = tiny();
        let new = with_copies(&old, "Old", &["New1".into(), "New2".into()]).expect("copied");
        let file = read(&new[6..]).expect("readable");
        assert_eq!(file.instance.len(), 3);
        assert_eq!(file.script.len(), 3);
        assert_eq!(file.body.len(), 9);
        assert_eq!(file.methods.entries.len(), 9);
        let text = |s: u32| &new[6..][file.string_text[s as usize - 1].clone()];
        let names: Vec<&[u8]> = file.instance.iter().map(|i| text(file.names[i.name as usize - 1].string)).collect();
        assert_eq!(names, [b"Old".as_slice(), b"New1", b"New2"]);
        // The second copy's script makes class 2 and puts it under its name.
        let script = &file.script[2];
        let body = file.body.iter().find(|b| b.method == script.init).unwrap();
        let code = &new[6..][body.code.clone()];
        let class_name = script.class.unwrap().0;
        assert_eq!(text(file.names[class_name as usize - 1].string), b"New2");
        assert!(code.windows(2).any(|w| w == [0x58, 2]), "{code:02x?}");
        assert!(code.ends_with(&[0x68, class_name as u8, 0x47]), "{code:02x?}");
        // findpropstrict names the copy's own multiname.
        let found = code[3];
        assert_eq!(text(file.names[found as usize - 1].string), b"New2");
        // The original is unchanged.
        assert_eq!(with_copies(&old, "Missing", &["X".into()]), None);
    }
}
