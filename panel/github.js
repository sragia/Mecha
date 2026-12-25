// What a link to an addon means. The page and the backend both read links with this.

const NAME = /^[\w.-]+$/;

/**
 * `{ zip }` for an archive somewhere, else `{ owner, repo }` on GitHub: with `tag` one release, with `ref` (all that follows /tree/,
 * a branch and maybe a folder), `commit` or `pull` the source. Null when a text is neither.
 */
export function parseLink(text) {
  const clean = text.trim().replace(/^git@github\.com:/i, 'https://github.com/');
  let url;
  try {
    url = new URL(/^(www\.)?github\.com\//i.test(clean) ? `https://${clean}` : clean);
  } catch {
    return null;
  }
  if (!/^https?:$/.test(url.protocol)) return null;
  const isGitHub = /^(www\.)?github\.com$/i.test(url.hostname);
  if (!isGitHub) return /\.zip$/i.test(url.pathname) ? { zip: url.href } : null;
  const [owner, name, kind, ...rest] = url.pathname.split('/').filter(Boolean).map(decodeURIComponent);
  const repo = name?.replace(/\.git$/, '');
  if (!NAME.test(owner ?? '') || !NAME.test(repo ?? '')) return null;
  const more = rest.join('/');
  if (kind === 'releases' && rest[0] === 'download') return { zip: url.href };
  if (kind === 'releases' && rest[0] === 'tag' && rest[1]) return { owner, repo, tag: rest.slice(1).join('/') };
  if (['tree', 'blob', 'commits'].includes(kind) && more) return { owner, repo, ref: more };
  if (kind === 'archive' && more) return { owner, repo, ref: more.replace(/^refs\/(heads|tags)\//, '').replace(/\.(zip|tar\.gz)$/, '') };
  if (kind === 'commit' && /^[0-9a-f]{7,40}$/i.test(more)) return { owner, repo, commit: more };
  if (kind === 'pull' && /^\d+$/.test(rest[0] ?? '')) return { owner, repo, pull: rest[0] };
  return { owner, repo };
}

const fileName = (link) => decodeURIComponent(new URL(link).pathname.split('/').pop()).replace(/\.zip$/i, '');

/** The name of the folder that a download is kept in. */
export const linkId = ({ zip, owner, repo, tag, ref, commit, pull }) =>
  (zip ? `zip-${fileName(zip)}` : [owner, repo, tag ?? ref ?? commit ?? (pull && `pull-${pull}`)].filter(Boolean).join('-')).replace(/[^\w.-]+/g, '-').slice(0, 100);

/** The same in words: `name`, `what` it gives, and `from` where. `isFixed` is for what never gets a newer version. */
export function describeLink({ zip, owner, repo, tag, ref, commit, pull }) {
  if (zip) return { name: fileName(zip), what: 'archive', from: new URL(zip).host.replace(/^www\./, ''), isFixed: true };
  const what = tag ? `release ${tag}` : ref ? `source of ${ref}` : commit ? `source at ${commit.slice(0, 7)}` : pull ? `pull request ${pull}` : 'newest release';
  return { name: `${owner}/${repo}`, what, from: 'GitHub', isFixed: Boolean(tag || commit) };
}
