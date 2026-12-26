declare module "fernet" {
  export class Secret {
    constructor(key: string);
  }
  export class Token {
    constructor(options: { secret: Secret; token?: string; ttl: number });
    encode(value: string): string;
    decode(): string;
  }
}
