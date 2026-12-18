@extends('layouts.app')
@section('content')
<ul>
@foreach ($orders as $order)
  <li>{{ $order->name }}</li>
@endforeach
</ul>
@endsection
