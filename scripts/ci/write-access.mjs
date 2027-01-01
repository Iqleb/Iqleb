export const WRITE_ACCESS = ["admin", "write"];

export const accessPath = (repo, login) => `repos/${repo}/collaborators/${encodeURIComponent(login)}/permission`;

export function writeAccess(api, repo) {
  const known = new Map();
  const lookUp = (login) => {
    try {
      return WRITE_ACCESS.includes(api("GET", accessPath(repo, login)).permission);
    } catch (error) {
      if (error.message.includes("(HTTP 404)")) return false;
      throw error;
    }
  };
  return (login) => {
    if (!login) return false;
    if (!known.has(login)) known.set(login, lookUp(login));
    return known.get(login);
  };
}
