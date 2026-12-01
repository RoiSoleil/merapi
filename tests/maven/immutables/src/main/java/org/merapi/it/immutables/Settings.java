package org.merapi.it.immutables;

import java.util.List;
import java.util.Optional;
import org.immutables.value.Value;

@Value.Immutable
public interface Settings {
    String name();

    @Value.Default
    default int retries() {
        return 3;
    }

    List<String> hosts();

    Optional<String> proxy();

    @Value.Check
    default void check() {
        if (retries() < 0) {
            throw new IllegalStateException("retries");
        }
    }
}
