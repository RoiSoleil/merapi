package app.impl;

import app.api.Greeter;

public abstract class Provided implements Greeter {
    private Provided() {
    }

    public static Greeter provider() {
        return name -> "provided " + name;
    }
}
