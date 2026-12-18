using NUnit.Framework;
using Shop;

namespace Legacy.Tests
{
    [TestFixture]
    public class LegacyTests
    {
        [Test]
        public void SumsNothing()
        {
            Assert.AreEqual(0, new Orders().Total(new int[0]));
        }

        [TestCase(5, false)]
        [TestCase(500, true)]
        public void Large(int total, bool expected)
        {
            Assert.That(new Orders().IsLarge(total), Is.EqualTo(expected));
        }
    }
}
