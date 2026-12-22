// Generated from Rust by Ferrous Native. Do not edit.
import 'ferrous-native';

declare module 'ferrous-native' {
  interface NativeModuleTypes {
    Primes: {
      /**
       * Whether `n` is a prime number.
       */
      isPrime(n: number): boolean;
      /**
       * The prime number at position `index`, counting from 1.
       */
      nth(index: number): Promise<number>;
    };
  }
}
