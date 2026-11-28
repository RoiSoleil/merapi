package app;

import app.api.Greeter;
import app.impl.Hello;
import java.sql.Connection;
import java.util.logging.Logger;

public class Main {
    static Connection connection;

    public static void main(String[] args) {
        Greeter greeter = new Hello();
        System.out.println(greeter.greet("module"));
        System.out.println(Logger.getGlobal().getName());
        System.out.println(connection == null);
    }
}
