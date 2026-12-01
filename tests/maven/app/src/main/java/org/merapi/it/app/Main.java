package org.merapi.it.app;

import java.math.BigDecimal;
import java.util.List;
import org.merapi.it.core.Customer;
import org.merapi.it.core.Registry;
import org.merapi.it.immutables.ImmutableSettings;
import org.merapi.it.immutables.Settings;
import org.merapi.it.lombok.Order;
import org.merapi.it.mapstruct.CustomerDto;
import org.merapi.it.mapstruct.CustomerMapper;

public final class Main {
    private Main() {
    }

    public static String run() {
        Customer ada = new Customer("Ada", 36, List.of("vip"));
        Registry<Customer> registry = new Registry<>();
        registry.add(ada);
        Order order = Order.builder().id("o-1").customer(ada)
                .line(new Order.Line("pen", 3, new BigDecimal("1.50"))).build().withPaid(true);
        CustomerDto dto = CustomerMapper.INSTANCE.toDto(ada);
        Settings settings = ImmutableSettings.builder().name("prod").addHosts("a", "b").build();
        return order.total() + " " + dto.getFullName() + " " + dto.getTier() + " " + settings.retries() + " "
                + registry.byTier() + " " + registry.describe(ada);
    }

    public static void main(String[] args) {
        System.out.println(run());
    }
}
