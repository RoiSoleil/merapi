package org.merapi.it.lombok;

import java.util.HashMap;
import java.util.Map;
import lombok.Data;
import lombok.EqualsAndHashCode;
import lombok.Getter;
import lombok.NoArgsConstructor;
import lombok.extern.java.Log;

@Data
@NoArgsConstructor
@EqualsAndHashCode(exclude = "stock")
@Log
public class Inventory {
    private String warehouse;
    private Map<String, Integer> stock = new HashMap<>();
    @Getter(lazy = true)
    private final String label = compute();

    private String compute() {
        return "inventory:" + warehouse;
    }

    public void receive(String product, int count) {
        stock.merge(product, count, Integer::sum);
        log.fine(() -> "received " + count + " " + product);
    }
}
