const alternatives = {
  sentence: ['I let the train leave.', 'The last train pulled away.'],
  word: ['backpack', 'ticket'],
};

const passage = document.querySelector('.passage');
for (const button of passage.querySelectorAll('[data-versions]')) {
  const text = button.querySelector('.variant');
  const versions = [text.textContent, ...alternatives[button.dataset.versions]];
  let index = 0;
  const dots = document.createElement('span');
  dots.className = 'versions';
  dots.setAttribute('aria-hidden', 'true');
  for (const version of versions) dots.append(document.createElement('i'));

  function step(delta) {
    index = (index + delta + versions.length) % versions.length;
    text.textContent = versions[index];
    for (const [i, dot] of Array.from(dots.children).entries()) {
      dot.classList.toggle('active', i === index);
    }
    text.append(dots);
  }

  step(0);
  button.addEventListener('click', () => step(1));
  button.addEventListener('keydown', (event) => {
    if (event.key !== 'ArrowLeft' && event.key !== 'ArrowRight') return;
    event.preventDefault();
    step(event.key === 'ArrowLeft' ? -1 : 1);
  });
}

const line = passage.querySelector('.cut-line');
line.addEventListener('click', () => {
  const ghosted = line.getAttribute('aria-pressed') !== 'true';
  line.setAttribute('aria-pressed', String(ghosted));
  line.querySelector('.annotation').textContent = ghosted ? 'Undo the cut' : 'Cut this line';
});
