package b;

import a.api.Api;

public class Main {
    public static void main(String[] args) {
        System.out.println(Api.hello());
        System.out.println(a.internal.Secret.value());
    }
}
