const controls = document.querySelector("#catalog-controls");
const search = document.querySelector("#catalog-search");
const family = document.querySelector("#catalog-family");
const count = document.querySelector("#catalog-count");
const rows = [...document.querySelectorAll("#catalog > li")];

function apply() {
  const query = search.value.trim().toLowerCase().replace(/^\./, "");
  let shown = 0;
  for (const row of rows) {
    const matches = row.dataset.search.includes(query) && (!family.value || row.dataset.family === family.value);
    row.hidden = !matches;
    if (matches) shown += 1;
  }
  count.textContent = `${shown} of ${rows.length} formats shown`;
}

controls.hidden = false;
search.addEventListener("input", apply);
family.addEventListener("change", apply);
apply();
