package org.merapi.it.lombok;

import java.math.BigDecimal;
import java.util.List;
import lombok.Builder;
import lombok.NonNull;
import lombok.Singular;
import lombok.Value;
import lombok.With;
import org.merapi.it.core.Customer;

@Value
@Builder(toBuilder = true)
public class Order {
    @NonNull
    String id;
    Customer customer;
    @Singular
    List<Line> lines;
    @With
    boolean paid;

    public BigDecimal total() {
        return lines.stream().map(Line::amount).reduce(BigDecimal.ZERO, BigDecimal::add);
    }

    @Value
    public static class Line {
        String product;
        int quantity;
        BigDecimal price;

        public BigDecimal amount() {
            return price.multiply(BigDecimal.valueOf(quantity));
        }
    }
}
