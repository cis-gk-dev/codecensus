import SwiftUI

struct CartView: View {
    let cart: Cart

    var body: some View {
        Text("\(cart.total)")
    }
}
