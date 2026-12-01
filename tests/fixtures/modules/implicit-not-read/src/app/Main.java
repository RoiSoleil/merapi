package app;

import java.sql.Connection;

public class Main {
    static Connection connection;

    public static void main(String[] args) {
        System.out.println(Helper.name());
        System.out.println(connection == null);
    }
}
