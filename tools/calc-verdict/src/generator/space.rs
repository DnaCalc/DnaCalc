use super::axis::{Axis, Draw, Env};
use super::counter::{Counter, position};
use super::{Argument, Result};
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

pub(super) enum SpaceSpec {
    Product(Vec<Vec<usize>>),
    Sample {
        count: u64,
        axes: Vec<usize>,
        seed: String,
    },
}

impl SpaceSpec {
    pub fn groups(&self) -> Vec<&[usize]> {
        match self {
            Self::Product(groups) => groups.iter().map(Vec::as_slice).collect(),
            Self::Sample { axes, .. } => axes.iter().map(std::slice::from_ref).collect(),
        }
    }
}

/// Transitive dependencies include the axes needed to compute a sampled or enumerated value.
pub(super) fn closure(axes: &[Axis], start: impl IntoIterator<Item = usize>) -> BTreeSet<usize> {
    let mut out = BTreeSet::new();
    let mut pending: Vec<_> = start.into_iter().collect();
    while let Some(a) = pending.pop() {
        if out.insert(a) {
            pending.extend(axes[a].dependencies(false));
        }
    }
    out
}

struct Prefix {
    end: u64,
    child: Arc<Layout>,
}
enum Layout {
    Leaf,
    Regular {
        total: u64,
        stride: u64,
        child: Arc<Layout>,
    },
    Ragged(Vec<Prefix>),
}

impl Layout {
    fn len(&self) -> u64 {
        match self {
            Self::Leaf => 1,
            Self::Regular { total, .. } => *total,
            Self::Ragged(parts) => parts.last().map_or(0, |p| p.end),
        }
    }
}

fn group_len(group: &[usize], env: &Env<'_>) -> Result<u64> {
    let len = env.axes[group[0]].len(env)?;
    for &other in &group[1..] {
        if env.axes[other].len(env)? != len {
            return Err("zipped axes have different lengths".into());
        }
    }
    Ok(len)
}

fn bind(group: &[usize], env: &mut Env<'_>, offset: u64) -> Result<()> {
    // Space validation allows dependencies only on earlier factors, including for a zip.
    for &id in group {
        env.bind(id, Some(env.axes[id].nth(env, offset)?));
    }
    Ok(())
}

struct Builder<'a> {
    groups: &'a [Vec<usize>],
    needed: Vec<Vec<usize>>,
    memo: Vec<HashMap<Vec<Argument>, Arc<Layout>>>,
    entries: &'a mut usize,
}

impl Builder<'_> {
    fn prepare(&mut self, j: usize, env: &mut Env<'_>) -> Result<Arc<Layout>> {
        if j == self.groups.len() {
            return Ok(Arc::new(Layout::Leaf));
        }
        let key = self.needed[j]
            .iter()
            .map(|&a| env.get(a))
            .collect::<Result<Vec<_>>>()?;
        if let Some(found) = self.memo[j].get(&key) {
            return Ok(found.clone());
        }
        let group = &self.groups[j];
        let n = group_len(group, env)?;
        let variable = group.iter().any(|a| self.needed[j + 1].contains(a));
        let layout = if n == 0 {
            Layout::Ragged(Vec::new())
        } else if variable {
            let size = usize::try_from(n)
                .ok()
                .filter(|&n| n <= (1 << 24) - *self.entries)
                .ok_or("prefix tables exceed 2^24 entries")?;
            *self.entries += size;
            let mut rows = Vec::with_capacity(size);
            let mut end = 0u64;
            for k in 0..n {
                bind(group, env, k)?;
                let child = self.prepare(j + 1, env)?;
                end = end
                    .checked_add(child.len())
                    .ok_or("space length exceeds u64")?;
                rows.push(Prefix { end, child });
            }
            for &id in group {
                env.bind(id, None);
            }
            Layout::Ragged(rows)
        } else {
            let child = self.prepare(j + 1, env)?;
            let stride = child.len();
            Layout::Regular {
                total: n.checked_mul(stride).ok_or("space length exceeds u64")?,
                stride,
                child,
            }
        };
        let layout = Arc::new(layout);
        self.memo[j].insert(key, layout.clone());
        Ok(layout)
    }
}

pub(super) struct Product {
    groups: Vec<Vec<usize>>,
    layout: Arc<Layout>,
}

impl Product {
    fn new(groups: Vec<Vec<usize>>, env: &mut Env<'_>, entries: &mut usize) -> Result<Self> {
        let mut needed = vec![Vec::new(); groups.len() + 1];
        let mut later_lengths = BTreeSet::new();
        for (j, group) in groups.iter().enumerate().rev() {
            let direct = group.iter().flat_map(|&a| env.axes[a].dependencies(true));
            later_lengths.extend(closure(env.axes, direct));
            needed[j] = groups[..j]
                .iter()
                .flatten()
                .filter(|a| later_lengths.contains(a))
                .copied()
                .collect();
        }
        let memo = (0..groups.len()).map(|_| HashMap::new()).collect();
        let layout = Builder {
            groups: &groups,
            needed,
            memo,
            entries,
        }
        .prepare(0, env)?;
        Ok(Self { groups, layout })
    }

    fn at(&self, mut i: u64, env: &mut Env<'_>) -> Result<()> {
        let mut layout = self.layout.as_ref();
        for group in &self.groups {
            let offset = match layout {
                Layout::Regular { stride, child, .. } => {
                    let offset = i / stride;
                    i %= stride;
                    layout = child;
                    offset
                }
                Layout::Ragged(rows) => {
                    let index = rows.partition_point(|r| r.end <= i);
                    if index > 0 {
                        i -= rows[index - 1].end;
                    }
                    layout = &rows[index].child;
                    index as u64
                }
                Layout::Leaf => unreachable!(),
            };
            bind(group, env, offset)?;
        }
        Ok(())
    }
}

pub(super) struct SampleAxis {
    axis: usize,
    primary: Counter,
    mantissa: Option<Counter>,
}

pub(super) enum Space {
    Product(Product),
    Sample { count: u64, draws: Vec<SampleAxis> },
}

impl Space {
    pub fn build(
        name: &str,
        spec: SpaceSpec,
        axes: &[Axis],
        names: &[String],
        entries: &mut usize,
    ) -> Result<Self> {
        match spec {
            SpaceSpec::Product(groups) => Ok(Self::Product(Product::new(
                groups,
                &mut Env::new(axes),
                entries,
            )?)),
            SpaceSpec::Sample {
                count,
                axes: ids,
                seed,
            } => Ok(Self::sample(name, count, &ids, &seed, axes, names)),
        }
    }

    fn sample(
        name: &str,
        count: u64,
        ids: &[usize],
        seed: &str,
        axes: &[Axis],
        names: &[String],
    ) -> Self {
        let draws = ids
            .iter()
            .map(|&axis| {
                let make = |suffix| Counter::new(name, &names[axis], seed, suffix);
                let mantissa = matches!(axes[axis], Axis::Random(Draw::LogUniform(..)))
                    .then(|| make("\nmantissa"));
                SampleAxis {
                    axis,
                    primary: make(""),
                    mantissa,
                }
            })
            .collect();
        Self::Sample { count, draws }
    }

    pub fn len(&self) -> u64 {
        match self {
            Self::Product(p) => p.layout.len(),
            Self::Sample { count, .. } => *count,
        }
    }

    pub fn at(&self, i: u64, env: &mut Env<'_>) -> Result<()> {
        match self {
            Self::Product(p) => p.at(i, env),
            Self::Sample { draws, .. } => {
                for draw in draws {
                    let axis = &env.axes[draw.axis];
                    let word = draw.primary.word(i);
                    let value = if let Axis::Random(kind) = axis {
                        kind.draw(word, draw.mantissa.map_or(0, |c| c.word(i)), i)
                    } else {
                        let n = axis.len(env)?;
                        if n == 0 {
                            return Err("sampled axis is empty".into());
                        }
                        axis.nth(env, position(word, n))?
                    };
                    env.bind(draw.axis, Some(value));
                }
                Ok(())
            }
        }
    }
}
