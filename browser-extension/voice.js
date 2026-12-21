const ids = JSON.parse(decodeURIComponent(location.hash.slice(1)));
const results = document.querySelector('ol');
if (!ids.length) results.textContent = 'No matches found.';
for (const id of ids) {
  const row = document.createElement('li');
  row.textContent = id;
  results.append(row);
}
