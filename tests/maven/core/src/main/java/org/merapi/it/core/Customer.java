package org.merapi.it.core;

import java.util.List;
import java.util.Objects;

public class Customer {
    private final String name;
    private final int age;
    private final List<String> tags;

    public Customer(String name, int age, List<String> tags) {
        this.name = Objects.requireNonNull(name);
        this.age = age;
        this.tags = List.copyOf(tags);
    }

    public String getName() {
        return name;
    }

    public int getAge() {
        return age;
    }

    public List<String> getTags() {
        return tags;
    }

    public Tier tier() {
        return switch (age / 30) {
            case 0 -> Tier.JUNIOR;
            case 1 -> Tier.REGULAR;
            default -> Tier.SENIOR;
        };
    }

    public enum Tier {
        JUNIOR, REGULAR, SENIOR
    }
}
