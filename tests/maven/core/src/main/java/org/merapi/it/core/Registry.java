package org.merapi.it.core;

import java.util.ArrayList;
import java.util.Comparator;
import java.util.List;
import java.util.Map;
import java.util.function.Predicate;
import java.util.stream.Collectors;

public final class Registry<T extends Customer> {
    private final List<T> items = new ArrayList<>();

    public void add(T item) {
        items.add(item);
    }

    public List<T> select(Predicate<? super T> filter) {
        return items.stream().filter(filter).sorted(Comparator.comparing(Customer::getName)).toList();
    }

    public Map<Customer.Tier, Long> byTier() {
        return items.stream().collect(Collectors.groupingBy(Customer::tier, Collectors.counting()));
    }

    public String describe(Object value) {
        return switch (value) {
            case Customer c when c.getAge() > 60 -> "senior " + c.getName();
            case Customer c -> "customer " + c.getName();
            case String s -> "text " + s.length();
            default -> "other";
        };
    }
}
