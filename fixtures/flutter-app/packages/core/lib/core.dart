class Money {
  final int cents;
  const Money(this.cents);
  Money operator +(Money other) => Money(cents + other.cents);
}
