import React, { Component, PureComponent } from 'react';
import $ from 'jquery';

class CustomerRow extends PureComponent {
  render() {
    return <tr><td>{this.props.name}</td></tr>;
  }
}

class App extends React.Component {
  componentDidMount() {
    $('#spinner').hide();
  }

  render() {
    return (
      <table>
        <CustomerRow name="Ledger" />
      </table>
    );
  }
}

class Footer extends Component {
  render() {
    return <footer />;
  }
}

function Banner() {
  return <h1>Portal</h1>;
}

export { CustomerRow, Footer, Banner };
export default App;
