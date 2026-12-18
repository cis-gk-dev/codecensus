describe('home', () => {
  it('loads', () => {
    cy.visit('/');
    cy.contains('clicked 0');
  });
});
