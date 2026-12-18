import React from 'react';

export class OrderList extends React.Component {
  static defaultProps = { orders: [] };

  constructor(props) {
    super(props);
    this.state = { filter: '' };
  }

  get visible() {
    return this.props.orders.filter((o) => o.status === this.state.filter);
  }

  handleChange = (event) => {
    this.setState({ filter: event.target.value });
  };

  render() {
    const { orders } = this.props;
    return (
      <ul>
        {orders.length > 0 ? orders.map((o) => <li key={o.id}>{o.id}</li>) : <li>none</li>}
      </ul>
    );
  }
}

export const Badge = ({ status }) => <span className={status === 'open' ? 'on' : 'off'}>{status}</span>;
