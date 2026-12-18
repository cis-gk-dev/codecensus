<?php
namespace Shop\Tests;

use PHPUnit\Framework\TestCase;
use Shop\Order;

class OrderTest extends TestCase
{
    public function testSumsPrices()
    {
        $this->assertEquals(6, (new Order())->total([1, 2, 3]));
    }

    public function test_large_orders()
    {
        $this->assertTrue((new Order())->isLarge(101));
        $this->assertFalse((new Order())->isLarge(5));
    }

    /**
     * @test
     */
    public function mocksTheOrder()
    {
        $mock = $this->createMock(Order::class);
        $mock->method('total')->willReturn(0);
        $this->assertSame(0, $mock->total([]));
    }

    #[\PHPUnit\Framework\Attributes\Test]
    public function throwsOnBadInput()
    {
        $this->expectException(\TypeError::class);
        (new Order())->total('x');
    }
}
