var jQuery = require('jquery');

function enhance() {
  jQuery('.grid').each(function () {
    jQuery(this).addClass('ready');
  });
  $.ajax({ url: '/api/customers' });
}

module.exports = { enhance: enhance };
